//! File tree model. Directories are read lazily, `.gitignore` is respected.

use std::cmp::Ordering;
use std::io;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

#[derive(Debug, Clone)]
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub expanded: bool,
    /// `None` until the directory is read.
    children: Option<Vec<Node>>,
}

/// A row of the flattened tree, as shown in the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub expanded: bool,
    pub depth: usize,
}

pub struct FileTree {
    root: Node,
    show_ignored: bool,
}

impl FileTree {
    pub fn open(root: impl AsRef<Path>) -> io::Result<Self> {
        let root = dunce_canonicalize(root.as_ref())?;
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.to_string_lossy().into_owned());
        let mut node = Node {
            path: root,
            name,
            is_dir: true,
            expanded: true,
            children: None,
        };
        node.children = Some(read_dir_sorted(&node.path, false));
        Ok(Self {
            root: node,
            show_ignored: false,
        })
    }

    pub fn show_ignored(&self) -> bool {
        self.show_ignored
    }

    /// Shows or hides what `.gitignore` hides; re-reads the open folders.
    pub fn set_show_ignored(&mut self, show: bool) {
        if self.show_ignored != show {
            self.show_ignored = show;
            self.refresh();
        }
    }

    pub fn root_path(&self) -> &Path {
        &self.root.path
    }

    pub fn root_name(&self) -> &str {
        &self.root.name
    }

    /// Visible rows, without the root itself.
    pub fn visible_entries(&self) -> Vec<VisibleEntry> {
        let mut out = Vec::new();
        if let Some(children) = &self.root.children {
            for child in children {
                collect_visible(child, 0, &mut out);
            }
        }
        out
    }

    pub fn toggle(&mut self, path: &Path) {
        if let Some(node) = find_mut(&mut self.root, path) {
            if !node.is_dir {
                return;
            }
            node.expanded = !node.expanded;
            if node.expanded && node.children.is_none() {
                node.children = Some(read_dir_sorted(&node.path, self.show_ignored));
            }
        }
    }

    /// Re-reads loaded directories, keeping expanded state.
    pub fn refresh(&mut self) {
        refresh_node(&mut self.root, self.show_ignored);
    }
}

fn collect_visible(node: &Node, depth: usize, out: &mut Vec<VisibleEntry>) {
    out.push(VisibleEntry {
        path: node.path.clone(),
        name: node.name.clone(),
        is_dir: node.is_dir,
        expanded: node.expanded,
        depth,
    });
    if node.expanded {
        if let Some(children) = &node.children {
            for child in children {
                collect_visible(child, depth + 1, out);
            }
        }
    }
}

fn find_mut<'a>(node: &'a mut Node, path: &Path) -> Option<&'a mut Node> {
    if node.path == path {
        return Some(node);
    }
    if !path.starts_with(&node.path) {
        return None;
    }
    node.children
        .as_mut()?
        .iter_mut()
        .find_map(|child| find_mut(child, path))
}

fn refresh_node(node: &mut Node, show_ignored: bool) {
    let Some(old_children) = node.children.take() else {
        return;
    };
    let mut fresh = read_dir_sorted(&node.path, show_ignored);
    for child in &mut fresh {
        if let Some(old) = old_children.iter().find(|o| o.path == child.path) {
            child.expanded = old.expanded;
            child.children = old.children.clone();
            refresh_node(child, show_ignored);
        }
    }
    node.children = Some(fresh);
}

/// Every file under `root` that isn't ignored, relative to it, with `/`
/// separators. Stops after `limit` files so a huge folder can't hang Ctrl+P.
pub fn project_files(root: &Path, limit: usize) -> Vec<String> {
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| e.file_name() != ".git")
        .build();
    let mut files: Vec<String> = walker
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter_map(|e| {
            let relative = e.path().strip_prefix(root).ok()?;
            Some(relative.to_string_lossy().replace('\\', "/"))
        })
        .take(limit)
        .collect();
    files.sort();
    files
}

fn read_dir_sorted(dir: &Path, show_ignored: bool) -> Vec<Node> {
    let walker = WalkBuilder::new(dir)
        .max_depth(Some(1))
        .hidden(false)
        .git_ignore(!show_ignored)
        .git_exclude(!show_ignored)
        .ignore(!show_ignored)
        .require_git(false) // apply .gitignore outside of git repos too
        .filter_entry(|e| e.file_name() != ".git")
        .build();

    let mut nodes: Vec<Node> = walker
        .filter_map(Result::ok)
        .filter(|e| e.depth() == 1)
        .map(|e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            Node {
                name: e.file_name().to_string_lossy().into_owned(),
                path: e.into_path(),
                is_dir,
                expanded: false,
                children: None,
            }
        })
        .collect();

    nodes.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    nodes
}

/// `canonicalize` returns `\\?\C:\...` paths on Windows; strip the prefix.
fn dunce_canonicalize(path: &Path) -> io::Result<PathBuf> {
    let canonical = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    {
        let s = canonical.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            if !stripped.starts_with("UNC\\") {
                return Ok(PathBuf::from(stripped));
            }
        }
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn lists_project_files_without_ignored_ones() {
        let dir = temp_project("files");
        assert_eq!(
            project_files(&dir, 100),
            [
                ".gitignore",
                "Cargo.toml",
                "README.md",
                "src/main.rs",
                "src/nested/mod.rs"
            ]
        );
        assert_eq!(project_files(&dir, 2).len(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    fn temp_project(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reicod-tree-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/nested")).unwrap();
        fs::create_dir_all(dir.join("target/debug")).unwrap();
        fs::write(dir.join("Cargo.toml"), "").unwrap();
        fs::write(dir.join("README.md"), "").unwrap();
        fs::write(dir.join(".gitignore"), "target/\n").unwrap();
        fs::write(dir.join("src/main.rs"), "").unwrap();
        fs::write(dir.join("src/nested/mod.rs"), "").unwrap();
        dir
    }

    fn names(tree: &FileTree) -> Vec<String> {
        tree.visible_entries()
            .iter()
            .map(|e| format!("{}{}", "  ".repeat(e.depth), e.name))
            .collect()
    }

    #[test]
    fn dirs_first_and_gitignore_respected() {
        let dir = temp_project("sort");
        let tree = FileTree::open(&dir).unwrap();
        assert_eq!(
            names(&tree),
            vec!["src", ".gitignore", "Cargo.toml", "README.md"]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn can_show_ignored() {
        let dir = temp_project("ignored");
        let mut tree = FileTree::open(&dir).unwrap();
        assert!(!names(&tree).contains(&"target".to_string()));
        tree.set_show_ignored(true);
        assert!(names(&tree).contains(&"target".to_string()));
        tree.set_show_ignored(false);
        assert!(!names(&tree).contains(&"target".to_string()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn toggle_loads_lazily() {
        let dir = temp_project("toggle");
        let mut tree = FileTree::open(&dir).unwrap();
        let src = tree.root_path().join("src");
        tree.toggle(&src);
        assert_eq!(
            names(&tree),
            vec![
                "src",
                "  nested",
                "  main.rs",
                ".gitignore",
                "Cargo.toml",
                "README.md"
            ]
        );
        tree.toggle(&src);
        assert_eq!(names(&tree).len(), 4);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn refresh_keeps_expanded_state() {
        let dir = temp_project("refresh");
        let mut tree = FileTree::open(&dir).unwrap();
        let src = tree.root_path().join("src");
        tree.toggle(&src);
        fs::write(src.join("lib.rs"), "").unwrap();
        tree.refresh();
        assert!(names(&tree).contains(&"  lib.rs".to_string()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
