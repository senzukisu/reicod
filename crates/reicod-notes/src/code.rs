//! Links from notes into code: `[[src/main.rs]]`, `[[src/main.rs#run]]`,
//! `[[src/main.rs:120]]`. A symbol is found by its name, so the link still
//! works after the code around it moves.

/// Where a code link points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLink {
    /// As written, with `/`: "src/main.rs".
    pub path: String,
    pub anchor: Anchor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    File,
    /// "run", or "Parser::run" for a method of a type.
    Symbol(String),
    /// 0-based.
    Line(usize),
}

/// Reads a link target (the part before `|`, `#` included). Links to notes give
/// `None`: a code link names a file with an extension other than Markdown.
pub fn code_link(target: &str) -> Option<CodeLink> {
    let target = target.trim();
    let (path, symbol) = match target.split_once('#') {
        Some((path, symbol)) => (path.trim(), Some(symbol.trim())),
        None => (target, None),
    };
    let (path, line) = match path.rsplit_once(':') {
        Some((file, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            (file, n.parse::<usize>().ok())
        }
        _ => (path, None),
    };
    let path = path.replace('\\', "/");
    let name = path.rsplit('/').next().unwrap_or(&path);
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())?;
    if ext.is_empty()
        || ext == "md"
        || ext == "markdown"
        || name.starts_with('.') && !name[1..].contains('.')
    {
        return None;
    }
    let anchor = match (symbol, line) {
        (Some(symbol), _) if !symbol.is_empty() => Anchor::Symbol(symbol.to_owned()),
        (_, Some(line)) => Anchor::Line(line.saturating_sub(1)),
        _ => Anchor::File,
    };
    Some(CodeLink { path, anchor })
}

/// The file a code link means: relative to the project, then to the note,
/// then any project file whose path ends with it ("main.rs" finds "src/main.rs").
/// `files` are project paths with `/`, as the file finder lists them.
pub fn resolve(
    path: &str,
    root: &std::path::Path,
    note_dir: &std::path::Path,
    files: &[String],
) -> Option<std::path::PathBuf> {
    for base in [root, note_dir] {
        let full = base.join(path);
        if full.is_file() {
            return Some(full);
        }
    }
    let wanted = path.trim_start_matches("./").to_lowercase();
    files
        .iter()
        .filter(|f| {
            let f = f.to_lowercase();
            f == wanted || f.ends_with(&format!("/{wanted}"))
        })
        .min_by_key(|f| f.len())
        .map(|f| root.join(f))
}

/// Words that start a definition, in the languages ReiCod knows.
const KEYWORDS: &[&str] = &[
    "fn",
    "struct",
    "enum",
    "trait",
    "impl",
    "type",
    "mod",
    "const",
    "static",
    "union",
    "macro_rules!",
    "class",
    "def",
    "function",
    "func",
    "interface",
    "namespace",
    "module",
    "let",
    "var",
    "val",
    "object",
    "record",
    "protocol",
    "extension",
    "typedef",
    "package",
];

/// Definitions in a file, in order: (name, 0-based line). Good enough to jump
/// to and to suggest; not a parser.
pub fn symbols(text: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for (line, content) in text.lines().enumerate() {
        if let Some(name) = defined_name(content) {
            out.push((name.to_owned(), line));
        }
    }
    out
}

/// The name a line defines, if it starts a definition.
fn defined_name(line: &str) -> Option<&str> {
    let words: Vec<&str> = line
        .split(|c: char| {
            c.is_whitespace() || c == '(' || c == '<' || c == '{' || c == ':' || c == '='
        })
        .filter(|w| !w.is_empty())
        .collect();
    let comment = ["//", "#", "/*", "*", "--", ";"];
    if words
        .first()
        .is_some_and(|w| comment.iter().any(|c| w.starts_with(c)))
    {
        return None;
    }
    let at = words.iter().position(|w| KEYWORDS.contains(w))?;
    // `impl Trait for Type` defines Type's part
    let name = if words[at] == "impl" {
        match words.iter().position(|w| *w == "for") {
            Some(f) => words.get(f + 1)?,
            None => words.get(at + 1)?,
        }
    } else {
        words.get(at + 1)?
    };
    let name = name.trim_matches(|c: char| !is_ident(c));
    (!name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit())).then_some(name)
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// The line a symbol is defined on. "Type::method" or "Type.method" looks for
/// the method after the type. Falls back to the first line that mentions the
/// name as a whole word.
pub fn find_symbol(text: &str, symbol: &str) -> Option<usize> {
    let parts: Vec<&str> = symbol
        .split("::")
        .flat_map(|p| p.split('.'))
        .filter(|p| !p.is_empty())
        .collect();
    let (last, owners) = parts.split_last()?;
    let defs = symbols(text);
    let mut from = 0;
    for owner in owners {
        if let Some((_, line)) = defs.iter().find(|(n, l)| *l >= from && n == owner) {
            from = *line;
        }
    }
    defs.iter()
        .find(|(n, l)| *l >= from && n == last)
        .or_else(|| defs.iter().find(|(n, _)| n == last))
        .map(|(_, l)| *l)
        .or_else(|| mention(text, last))
}

fn mention(text: &str, name: &str) -> Option<usize> {
    text.lines().position(|line| {
        line.match_indices(name).any(|(i, _)| {
            let before = line[..i].chars().next_back();
            let after = line[i + name.len()..].chars().next();
            !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_code_links() {
        assert_eq!(
            code_link("src/main.rs"),
            Some(CodeLink {
                path: "src/main.rs".into(),
                anchor: Anchor::File
            })
        );
        assert_eq!(
            code_link("src/main.rs#run").unwrap().anchor,
            Anchor::Symbol("run".into())
        );
        assert_eq!(code_link("lib.rs:120").unwrap().anchor, Anchor::Line(119));
        assert_eq!(code_link(r"src\app.py").unwrap().path, "src/app.py");
    }

    #[test]
    fn notes_are_not_code() {
        assert_eq!(code_link("Ideas"), None);
        assert_eq!(code_link("projects/Plan"), None);
        assert_eq!(code_link("Plan.md"), None);
        assert_eq!(code_link("Note#Heading"), None);
        assert_eq!(code_link(".gitignore"), None);
    }

    const RUST: &str = "use std::io;\n\
pub struct Parser {\n    pos: usize,\n}\n\n\
impl Parser {\n    pub fn new() -> Self {\n        todo!()\n    }\n\n    pub fn run(&mut self) {}\n}\n\n\
impl Default for Parser {\n    fn default() -> Self { Self::new() }\n}\n\n\
fn run() {}\n";

    #[test]
    fn finds_definitions() {
        assert_eq!(find_symbol(RUST, "Parser"), Some(1));
        assert_eq!(find_symbol(RUST, "Parser::run"), Some(10));
        assert_eq!(find_symbol(RUST, "run"), Some(10));
        assert_eq!(find_symbol(RUST, "default"), Some(14));
        assert_eq!(find_symbol(RUST, "pos"), Some(2));
        assert_eq!(find_symbol(RUST, "missing"), None);
    }

    #[test]
    fn other_languages() {
        let py = "import os\n\nclass Shop:\n    def buy(self, item):\n        pass\n\ndef main():\n    Shop().buy(1)\n";
        assert_eq!(find_symbol(py, "Shop.buy"), Some(3));
        assert_eq!(find_symbol(py, "main"), Some(6));
        let js = "// function fake() {}\nexport function render(el) {}\nconst API = 'x';\n";
        assert_eq!(find_symbol(js, "render"), Some(1));
        assert_eq!(find_symbol(js, "API"), Some(2));
        assert_eq!(find_symbol(js, "fake"), Some(0)); // only a mention
    }

    #[test]
    fn resolves_by_the_end_of_the_path() {
        let root = std::path::Path::new("Z:/nowhere");
        let files = vec!["src/main.rs".to_owned(), "tools/src/main.rs".to_owned()];
        assert_eq!(
            resolve("main.rs", root, root, &files),
            Some(root.join("src/main.rs"))
        );
        assert_eq!(
            resolve("tools/src/main.rs", root, root, &files),
            Some(root.join("tools/src/main.rs"))
        );
        assert_eq!(resolve("other.rs", root, root, &files), None);
    }

    #[test]
    fn lists_symbols() {
        let names: Vec<_> = symbols(RUST).into_iter().map(|(n, _)| n).collect();
        assert_eq!(
            names,
            ["Parser", "Parser", "new", "run", "Parser", "default", "run"]
        );
    }
}
