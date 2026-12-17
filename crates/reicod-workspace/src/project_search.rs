//! Searching every file of a project at once: code and notes together, notes
//! first. Plain text or a regex, line by line; binary and huge files are skipped.

use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use regex::{Regex, RegexBuilder};

/// What to look for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

impl Query {
    /// `None` for an empty query; `Err` for a regex that doesn't compile.
    pub fn build(&self) -> Result<Option<Regex>, regex::Error> {
        if self.text.is_empty() {
            return Ok(None);
        }
        let mut pattern = if self.regex {
            self.text.clone()
        } else {
            regex::escape(&self.text)
        };
        if self.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .size_limit(1 << 20)
            .build()
            .map(Some)
    }
}

/// One matching line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Relative to the project, with `/`.
    pub path: String,
    /// 0-based.
    pub line: usize,
    /// The line, trimmed and cut to a readable length.
    pub preview: String,
    /// Byte ranges of the matches inside `preview`.
    pub ranges: Vec<Range<usize>>,
}

#[derive(Debug, Clone, Default)]
pub struct Results {
    pub hits: Vec<Hit>,
    /// Files with at least one hit.
    pub files: usize,
    /// Stopped at the limit: there are more.
    pub truncated: bool,
}

/// Files bigger than this are skipped: a log or a bundle, not something to read.
const MAX_FILE: u64 = 2 * 1024 * 1024;
/// How much of a line is kept around the first match.
const PREVIEW_CHARS: usize = 160;

/// Whether a path is a note (Markdown); notes come first in the results.
pub fn is_note(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// Searches `files` (relative to `root`), notes before code, at most `limit`
/// hits. Setting `cancel` stops it early with what it has.
pub fn search(
    root: &Path,
    files: &[String],
    regex: &Regex,
    limit: usize,
    cancel: &AtomicBool,
) -> Results {
    let mut ordered: Vec<&String> = files.iter().collect();
    ordered.sort_by_key(|f| (!is_note(f), f.to_lowercase()));

    let mut results = Results::default();
    for file in ordered {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let full = root.join(file);
        if std::fs::metadata(&full).map_or(true, |m| m.len() > MAX_FILE) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        if bytes[..bytes.len().min(8192)].contains(&0) {
            continue; // binary
        }
        let text = String::from_utf8_lossy(&bytes);
        let before = results.hits.len();
        for (line, content) in text.lines().enumerate() {
            if !regex.is_match(content) {
                continue;
            }
            if results.hits.len() >= limit {
                results.truncated = true;
                break;
            }
            results.hits.push(hit(file, line, content, regex));
        }
        if results.hits.len() > before {
            results.files += 1;
        }
        if results.truncated {
            break;
        }
    }
    results
}

fn hit(path: &str, line: usize, content: &str, regex: &Regex) -> Hit {
    let trimmed = content.trim_start();
    let shift = content.len() - trimmed.len();
    let first = regex.find(content).map_or(0, |m| m.start());
    // a long line: start a little before the first match
    let mut start = shift;
    if trimmed.chars().count() > PREVIEW_CHARS {
        start = first.saturating_sub(40).max(shift);
        while !content.is_char_boundary(start) {
            start -= 1;
        }
    }
    let end = content[start..]
        .char_indices()
        .nth(PREVIEW_CHARS)
        .map_or(content.len(), |(i, _)| start + i);
    let prefix = if start > shift { "…" } else { "" };
    let preview = format!("{prefix}{}", content[start..end].trim_end());
    let ranges = regex
        .find_iter(&preview)
        .filter(|m| !m.is_empty())
        .map(|m| m.range())
        .collect();
    Hit {
        path: path.to_owned(),
        line,
        preview,
        ranges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempdir::Dir, Vec<String>) {
        let dir = tempdir::Dir::new();
        dir.write(
            "src/main.rs",
            "fn main() {\n    let parser = Parser::new();\n}\n",
        );
        dir.write(
            "notes/Parser.md",
            "# Parser\n\nThe parser reads [[src/main.rs]].\n",
        );
        dir.write("data.bin", "par\0ser");
        let files = vec![
            "data.bin".to_owned(),
            "notes/Parser.md".to_owned(),
            "src/main.rs".to_owned(),
        ];
        (dir, files)
    }

    fn run(query: Query) -> Results {
        let (dir, files) = project();
        let regex = query.build().unwrap().unwrap();
        search(dir.path(), &files, &regex, 100, &AtomicBool::new(false))
    }

    #[test]
    fn notes_come_first_and_binaries_are_skipped() {
        let results = run(Query {
            text: "parser".into(),
            ..Default::default()
        });
        let paths: Vec<_> = results
            .hits
            .iter()
            .map(|h| (h.path.as_str(), h.line))
            .collect();
        assert_eq!(
            paths,
            [
                ("notes/Parser.md", 0),
                ("notes/Parser.md", 2),
                ("src/main.rs", 1)
            ]
        );
        assert_eq!(results.files, 2);
        let hit = &results.hits[2];
        assert_eq!(hit.preview, "let parser = Parser::new();");
        assert_eq!(hit.ranges, [4..10, 13..19]);
    }

    #[test]
    fn case_word_and_regex() {
        let case = run(Query {
            text: "Parser".into(),
            case_sensitive: true,
            ..Default::default()
        });
        assert_eq!(case.hits.len(), 2);
        let word = run(Query {
            text: "pars".into(),
            whole_word: true,
            ..Default::default()
        });
        assert!(word.hits.is_empty());
        let regex = run(Query {
            text: r"fn \w+\(".into(),
            regex: true,
            ..Default::default()
        });
        assert_eq!(regex.hits.len(), 1);
    }

    #[test]
    fn stops_at_the_limit() {
        let (dir, files) = project();
        let regex = Query {
            text: "e".into(),
            ..Default::default()
        }
        .build()
        .unwrap()
        .unwrap();
        let results = search(dir.path(), &files, &regex, 2, &AtomicBool::new(false));
        assert_eq!(results.hits.len(), 2);
        assert!(results.truncated);
    }

    #[test]
    fn bad_regex_and_empty_query() {
        assert!(Query {
            text: "(".into(),
            regex: true,
            ..Default::default()
        }
        .build()
        .is_err());
        assert!(Query::default().build().unwrap().is_none());
    }

    #[test]
    fn long_lines_are_cut_around_the_match() {
        let line = format!("{}needle{}", "a".repeat(300), "b".repeat(300));
        let regex = Regex::new("needle").unwrap();
        let hit = hit("x.txt", 0, &line, &regex);
        assert!(hit.preview.starts_with('…'));
        assert!(hit.preview.chars().count() <= PREVIEW_CHARS + 1);
        let r = hit.ranges[0].clone();
        assert_eq!(&hit.preview[r], "needle");
    }

    /// A throwaway folder, removed on drop.
    mod tempdir {
        use std::path::{Path, PathBuf};

        pub struct Dir(PathBuf);

        impl Dir {
            pub fn new() -> Self {
                use std::sync::atomic::{AtomicUsize, Ordering};
                static N: AtomicUsize = AtomicUsize::new(0);
                let path = std::env::temp_dir().join(format!(
                    "reicod-search-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&path).unwrap();
                Self(path)
            }

            pub fn path(&self) -> &Path {
                &self.0
            }

            pub fn write(&self, rel: &str, text: &str) {
                let path = self.0.join(rel);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
        }

        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
}
