use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use reicod_editor::{Buffer, TextEdit};
use ropey::Rope;
use tree_sitter::{InputEdit, Node, Parser, Point, QueryCursor, StreamingIterator, Tree};

use crate::highlight::{Flattener, Highlight};
use crate::language::{Language, LanguageError};

/// Syntax tree of one buffer, kept up to date incrementally.
pub struct Syntax {
    language: Arc<Language>,
    parser: Parser,
    tree: Option<Tree>,
    /// Buffer version the tree was parsed from.
    version: u64,
    /// Answers since the last edit. A redraw asks for the same ranges (the
    /// visible lines and the minimap), so only edits and scrolling do the work.
    cache: RefCell<Vec<Cached>>,
}

type Cached = (Range<usize>, Rc<[Highlight]>);

/// Two panes' worth of visible lines and minimaps.
const CACHED_RANGES: usize = 4;

impl Syntax {
    pub fn new(language: Arc<Language>, buffer: &Buffer) -> Result<Self, Arc<LanguageError>> {
        language.highlights()?;
        let mut parser = Parser::new();
        parser
            .set_language(language.grammar())
            .expect("grammar built against an incompatible tree-sitter");
        let mut syntax = Self {
            language,
            parser,
            tree: None,
            version: buffer.version(),
            cache: RefCell::default(),
        };
        syntax.reparse(buffer.rope(), None);
        Ok(syntax)
    }

    pub fn language(&self) -> &Arc<Language> {
        &self.language
    }

    pub fn tree(&self) -> Option<&Tree> {
        self.tree.as_ref()
    }

    /// Reparses whatever changed since the last call.
    pub fn sync(&mut self, buffer: &Buffer) {
        if buffer.version() == self.version {
            return;
        }
        let old_tree = match (self.tree.take(), buffer.edits_since(self.version)) {
            (Some(mut tree), Some(edits)) => {
                for edit in edits {
                    tree.edit(&input_edit(edit));
                }
                Some(tree)
            }
            // too far behind, start from scratch
            _ => None,
        };
        self.version = buffer.version();
        self.cache.get_mut().clear();
        self.reparse(buffer.rope(), old_tree.as_ref());
    }

    fn reparse(&mut self, rope: &Rope, old_tree: Option<&Tree>) {
        let len = rope.len_bytes();
        let mut read = |byte: usize, _: Point| -> &[u8] {
            if byte >= len {
                return &[];
            }
            let (chunk, chunk_start, _, _) = rope.chunk_at_byte(byte);
            &chunk.as_bytes()[byte - chunk_start..]
        };
        self.tree = self.parser.parse_with_options(&mut read, old_tree, None);
    }

    /// Highlights intersecting `bytes`, flat and sorted.
    pub fn highlights(&self, rope: &Rope, bytes: Range<usize>) -> Rc<[Highlight]> {
        let mut cache = self.cache.borrow_mut();
        if let Some((_, spans)) = cache.iter().find(|(range, _)| *range == bytes) {
            return spans.clone();
        }
        let spans: Rc<[Highlight]> = self.query(rope, bytes.clone()).into();
        if cache.len() == CACHED_RANGES {
            cache.remove(0);
        }
        cache.push((bytes, spans.clone()));
        spans
    }

    fn query(&self, rope: &Rope, bytes: Range<usize>) -> Vec<Highlight> {
        let (Some(tree), Ok((query, map))) = (&self.tree, self.language.highlights()) else {
            return Vec::new();
        };
        let bytes = bytes.start.min(rope.len_bytes())..bytes.end.min(rope.len_bytes());
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(bytes.clone());

        let text = |node: Node| {
            rope.byte_slice(node.byte_range())
                .chunks()
                .map(str::as_bytes)
        };
        let mut captures = cursor.captures(query, tree.root_node(), text);
        let mut flat = Flattener::new(bytes);
        while let Some((m, i)) = captures.next() {
            let capture = m.captures()[*i];
            if let Some(id) = map.get(capture.index) {
                flat.add(capture.node.byte_range(), id);
            }
        }
        flat.finish()
    }
}

fn input_edit(edit: &TextEdit) -> InputEdit {
    let point = |(row, column)| Point { row, column };
    InputEdit {
        start_byte: edit.start_byte,
        old_end_byte: edit.old_end_byte,
        new_end_byte: edit.new_end_byte,
        start_position: point(edit.start_point),
        old_end_position: point(edit.old_end_point),
        new_end_position: point(edit.new_end_point),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::LanguageRegistry;

    fn rust(text: &str) -> (Buffer, Syntax) {
        let registry = LanguageRegistry::builtin();
        let buffer = Buffer::from_text(text);
        let syntax = Syntax::new(registry.for_path(Path::new("x.rs")).unwrap(), &buffer).unwrap();
        (buffer, syntax)
    }

    fn named(buffer: &Buffer, syntax: &Syntax) -> Vec<(String, &'static str)> {
        let rope = buffer.rope();
        syntax
            .highlights(rope, 0..rope.len_bytes())
            .iter()
            .map(|h| (rope.byte_slice(h.range.clone()).to_string(), h.id.name()))
            .collect()
    }

    #[test]
    fn highlights_rust() {
        let (buffer, syntax) = rust("fn main() {\n    let s = \"ok\\n\"; // hi\n}\n");
        let spans = named(&buffer, &syntax);
        let has = |text: &str, name: &str| spans.iter().any(|(t, n)| t == text && *n == name);
        assert!(has("fn", "keyword"), "{spans:?}");
        assert!(has("main", "function"), "{spans:?}");
        assert!(has("let", "keyword"), "{spans:?}");
        assert!(has("\\n", "escape"), "{spans:?}");
        assert!(has("// hi", "comment"), "{spans:?}");
    }

    #[test]
    fn incremental_reparse_matches_full_parse() {
        let (mut buffer, mut syntax) = rust("fn a() {}\n");
        buffer.replace(0..0, "// тест\n");
        let end = buffer.len_chars();
        buffer.replace(end..end, "struct Ё { x: u8 }\n");
        buffer.replace(8..10, "pub fn");
        syntax.sync(&buffer);

        let (_, fresh) = rust(&buffer.text());
        assert_eq!(
            syntax.tree().unwrap().root_node().to_sexp(),
            fresh.tree().unwrap().root_node().to_sexp()
        );
        assert_eq!(named(&buffer, &syntax), named(&buffer, &fresh));
        assert!(!syntax.tree().unwrap().root_node().has_error());
    }

    #[test]
    fn an_edit_drops_cached_highlights() {
        let (mut buffer, mut syntax) = rust("fn a() {}\n");
        let all = 0..buffer.rope().len_bytes();
        let first = syntax.highlights(buffer.rope(), all.clone());
        assert!(Rc::ptr_eq(
            &first,
            &syntax.highlights(buffer.rope(), all.clone())
        ));

        // same length, so the same range has to give a new answer
        buffer.replace(0..2, "//");
        syntax.sync(&buffer);
        assert_ne!(first, syntax.highlights(buffer.rope(), all));
    }

    #[test]
    fn every_builtin_language_highlights_a_sample() {
        let samples = [
            ("a.rs", "fn main() { let x = 1; }"),
            ("a.toml", "[package]\nname = \"x\""),
            ("a.json", "{\"a\": 1}"),
            ("a.py", "def f(x):\n    return 1"),
            ("a.js", "function f() { return 1; }"),
            ("a.ts", "function f(): number { return 1; }"),
            ("a.tsx", "const a = <div>hi</div>;"),
            ("a.c", "int main(void) { return 0; }"),
            ("a.cpp", "class A { public: int f(); };"),
            ("a.cs", "class A { void F() { return; } }"),
            ("a.go", "package main\nfunc main() {}"),
            ("a.java", "class A { void f() { return; } }"),
            ("a.kt", "fun main() { val x = \"hi\" }"),
            ("a.html", "<div class=\"a\">hi</div>"),
            ("a.css", "a { color: red; }"),
            ("a.md", "# Title\n\n```rust\nfn x() {}\n```\n"),
            ("a.yaml", "key: value # c"),
            ("a.sh", "echo \"hi\" # c"),
            ("a.ps1", "function F { Write-Host \"hi\" }"),
            ("a.lua", "local function f() return 1 end"),
            ("a.php", "<?php function f() { return 1; }"),
            ("a.rb", "def f\n  1\nend"),
            ("a.sql", "SELECT a FROM t WHERE b = 1;"),
            ("a.swift", "func f() -> Int { return 1 }"),
            ("a.zig", "pub fn main() void {}"),
            ("a.scala", "object A { def f = 1 }"),
            ("a.hs", "main = putStrLn \"hi\""),
            ("a.xml", "<a b=\"c\">d</a>"),
            ("a.ex", "defmodule A do\n  def f, do: 1\nend"),
        ];
        let registry = LanguageRegistry::builtin();
        assert_eq!(samples.len(), registry.languages().count());
        for (path, text) in samples {
            let language = registry.for_path(Path::new(path)).unwrap();
            let buffer = Buffer::from_text(text);
            let syntax = Syntax::new(language.clone(), &buffer).unwrap();
            let rope = buffer.rope();
            let spans = syntax.highlights(rope, 0..rope.len_bytes());
            assert!(
                !spans.is_empty(),
                "{}: nothing highlighted",
                language.name()
            );
        }
    }
}
