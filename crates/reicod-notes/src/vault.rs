//! A vault: every note under a folder, with links resolved both ways.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

use crate::parse::{parse, Note};

/// A link to a note from another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlink {
    pub from: PathBuf,
    /// 0-based line of the link in `from`.
    pub line: usize,
    /// That line, trimmed, to show around the link.
    pub context: String,
}

#[derive(Default)]
pub struct Vault {
    root: PathBuf,
    notes: BTreeMap<PathBuf, Indexed>,
}

struct Indexed {
    note: Note,
    lines: Vec<String>,
}

/// Stops a huge folder (a whole drive) from hanging the app.
const MAX_NOTES: usize = 20_000;

impl Vault {
    /// Reads every `.md` under `root`, skipping what `.gitignore` hides.
    pub fn scan(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let mut vault = Vault {
            root: root.clone(),
            notes: BTreeMap::new(),
        };
        let walker = WalkBuilder::new(&root)
            .hidden(true)
            .require_git(false)
            .filter_entry(|e| e.file_name() != ".git" && e.file_name() != "node_modules")
            .build();
        for entry in walker.filter_map(Result::ok).take(MAX_NOTES * 4) {
            if vault.notes.len() >= MAX_NOTES {
                break;
            }
            let path = entry.path();
            if entry.file_type().is_some_and(|t| t.is_file()) && crate::is_note(path) {
                if let Ok(text) = std::fs::read_to_string(path) {
                    vault.update(path.to_path_buf(), &text);
                }
            }
        }
        vault
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn len(&self) -> usize {
        self.notes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    pub fn note(&self, path: &Path) -> Option<&Note> {
        self.notes.get(path).map(|n| &n.note)
    }

    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.notes.keys().map(PathBuf::as_path)
    }

    /// Re-reads one note after it was saved or created.
    pub fn update(&mut self, path: PathBuf, text: &str) {
        let lines = text.lines().map(|l| l.trim().to_owned()).collect();
        self.notes.insert(
            path,
            Indexed {
                note: parse(text),
                lines,
            },
        );
    }

    pub fn remove(&mut self, path: &Path) {
        self.notes.remove(path);
    }

    /// The note a link points to. A bare name matches any note with that file
    /// name: the one in the same folder wins, then the one nearest the root.
    /// A path ("projects/Plan") matches the end of a note's path.
    pub fn resolve(&self, target: &str, from: &Path) -> Option<PathBuf> {
        if target.is_empty() {
            return Some(from.to_path_buf());
        }
        let wanted: Vec<String> = target
            .split('/')
            .filter(|p| !p.is_empty())
            .map(str::to_lowercase)
            .collect();
        let matches = |path: &Path| {
            let rel = path.strip_prefix(&self.root).unwrap_or(path);
            let mut parts: Vec<String> = rel
                .iter()
                .map(|p| p.to_string_lossy().to_lowercase())
                .collect();
            if let Some(last) = parts.last_mut() {
                if let Some(stem) = Path::new(last.as_str()).file_stem() {
                    *last = stem.to_string_lossy().into_owned();
                }
            }
            parts.ends_with(&wanted)
        };
        let folder = from.parent();
        self.notes
            .keys()
            .filter(|p| matches(p))
            .min_by_key(|p| {
                (
                    p.parent() != folder,
                    p.components().count(),
                    p.as_os_str().len(),
                )
            })
            .cloned()
    }

    /// Where a new note for a link that points nowhere goes: next to the note
    /// with the link (a path in the link is kept, relative to the vault).
    pub fn path_for_new(&self, target: &str, from: &Path) -> PathBuf {
        let file = format!("{}.md", target.trim().trim_end_matches(".md"));
        if target.contains('/') {
            self.root.join(file)
        } else {
            from.parent().unwrap_or(&self.root).join(file)
        }
    }

    /// Notes linking to `path`, in path order.
    pub fn backlinks(&self, path: &Path) -> Vec<Backlink> {
        let mut out = Vec::new();
        for (from, indexed) in &self.notes {
            if from == path {
                continue;
            }
            for link in &indexed.note.links {
                if link.target.is_empty() {
                    continue;
                }
                if self.resolve(&link.target, from).as_deref() == Some(path) {
                    out.push(Backlink {
                        from: from.clone(),
                        line: link.line,
                        context: indexed.lines.get(link.line).cloned().unwrap_or_default(),
                    });
                }
            }
        }
        out
    }

    /// Every tag with the notes that have it. `#work/rust` also counts for `#work`.
    pub fn tags(&self) -> BTreeMap<String, Vec<PathBuf>> {
        let mut tags: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for (path, indexed) in &self.notes {
            for tag in &indexed.note.tags {
                let tag = tag.to_lowercase();
                let mut prefix = String::new();
                for part in tag.split('/') {
                    if !prefix.is_empty() {
                        prefix.push('/');
                    }
                    prefix.push_str(part);
                    let notes = tags.entry(prefix.clone()).or_default();
                    if notes.last() != Some(path) {
                        notes.push(path.clone());
                    }
                }
            }
        }
        tags
    }

    /// Links that point to no note, as (from, target).
    pub fn unresolved(&self) -> Vec<(PathBuf, String)> {
        let mut out = Vec::new();
        for (from, indexed) in &self.notes {
            for link in &indexed.note.links {
                if !link.target.is_empty() && self.resolve(&link.target, from).is_none() {
                    out.push((from.clone(), link.target.clone()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn vault(name: &str, files: &[(&str, &str)]) -> (PathBuf, Vault) {
        let dir = std::env::temp_dir().join(format!("reicod-vault-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let vault = Vault::scan(&dir);
        (dir, vault)
    }

    #[test]
    fn resolves_and_backlinks() {
        let (dir, vault) = vault(
            "links",
            &[
                ("Ideas.md", "# Ideas\nsee [[Plan]] and [[projects/Plan]]"),
                ("Plan.md", "top plan, back to [[ideas]]"),
                ("projects/Plan.md", "nested plan #work/rust"),
                ("projects/Notes.md", "[[Plan]] here means the nested one"),
                ("code.rs", "[[Ideas]] isn't a note"),
            ],
        );
        assert_eq!(vault.len(), 4);
        let from_root = dir.join("Ideas.md");
        assert_eq!(vault.resolve("Plan", &from_root), Some(dir.join("Plan.md")));
        assert_eq!(
            vault.resolve("projects/Plan", &from_root),
            Some(dir.join("projects/Plan.md"))
        );
        // the same folder wins
        let nested = dir.join("projects/Notes.md");
        assert_eq!(
            vault.resolve("Plan", &nested),
            Some(dir.join("projects/Plan.md"))
        );
        assert_eq!(vault.resolve("Missing", &nested), None);

        let back = vault.backlinks(&dir.join("projects/Plan.md"));
        let from: Vec<_> = back.iter().map(|b| b.from.clone()).collect();
        assert_eq!(from, [dir.join("Ideas.md"), dir.join("projects/Notes.md")]);
        assert_eq!(back[0].line, 1);
        assert_eq!(back[0].context, "see [[Plan]] and [[projects/Plan]]");
        // case doesn't matter
        assert_eq!(vault.backlinks(&dir.join("Ideas.md")).len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tags_and_updates() {
        let (dir, mut vault) = vault("tags", &[("a.md", "#work/rust #idea"), ("b.md", "#Work")]);
        let tags = vault.tags();
        assert_eq!(tags["work"].len(), 2);
        assert_eq!(tags["work/rust"], [dir.join("a.md")]);
        assert_eq!(tags["idea"].len(), 1);

        vault.update(dir.join("b.md"), "no tags now, but [[c]]");
        assert_eq!(vault.tags()["work"].len(), 1);
        assert_eq!(vault.unresolved(), [(dir.join("b.md"), "c".to_owned())]);
        assert_eq!(vault.path_for_new("c", &dir.join("b.md")), dir.join("c.md"));
        assert_eq!(
            vault.path_for_new("deep/c", &dir.join("b.md")),
            dir.join("deep/c.md")
        );
        vault.remove(&dir.join("a.md"));
        assert!(!vault.tags().contains_key("idea"));
        fs::remove_dir_all(dir).unwrap();
    }
}
