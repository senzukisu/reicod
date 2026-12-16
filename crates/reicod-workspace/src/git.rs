//! Current branch for the title bar, read straight from `.git/HEAD`.

use std::fs;
use std::path::{Path, PathBuf};

/// Branch of the repo containing `path`; short hash for a detached HEAD.
pub fn current_branch(path: &Path) -> Option<String> {
    let git_dir = find_git_dir(path)?;
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    parse_head(&head)
}

/// Folder name of the linked worktree containing `path`, `None` for the main
/// one or outside a repo.
pub fn linked_worktree_name(path: &Path) -> Option<String> {
    let dir = path.ancestors().find(|dir| dir.join(".git").exists())?;
    dir.join(".git")
        .is_file()
        .then(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .flatten()
}

/// Walks up from `path`. `.git` may also be a `gitdir:` file (worktrees, submodules).
fn find_git_dir(path: &Path) -> Option<PathBuf> {
    for dir in path.ancestors() {
        let candidate = dir.join(".git");
        if candidate.is_dir() {
            return Some(candidate);
        }
        if candidate.is_file() {
            let content = fs::read_to_string(&candidate).ok()?;
            let target = content.trim().strip_prefix("gitdir:")?.trim();
            let target = PathBuf::from(target);
            return Some(if target.is_absolute() {
                target
            } else {
                dir.join(target)
            });
        }
    }
    None
}

fn parse_head(head: &str) -> Option<String> {
    let head = head.trim();
    if let Some(reference) = head.strip_prefix("ref:") {
        let reference = reference.trim();
        return Some(
            reference
                .strip_prefix("refs/heads/")
                .unwrap_or(reference)
                .to_string(),
        );
    }
    (head.len() >= 7 && head.chars().all(|c| c.is_ascii_hexdigit())).then(|| head[..7].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_and_detached_head() {
        assert_eq!(
            parse_head("ref: refs/heads/main\n").as_deref(),
            Some("main")
        );
        assert_eq!(
            parse_head("ref: refs/heads/feature/notes").as_deref(),
            Some("feature/notes")
        );
        assert_eq!(
            parse_head("3f2a9c1e0b7d4a5f6e8c9b0a1d2e3f4a5b6c7d8e").as_deref(),
            Some("3f2a9c1")
        );
        assert_eq!(parse_head("garbage"), None);
    }

    #[test]
    fn finds_repo_from_subdirectory_and_worktree_file() {
        let root = std::env::temp_dir().join(format!("reicod-git-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("repo/.git")).unwrap();
        fs::create_dir_all(root.join("repo/src/deep")).unwrap();
        fs::write(root.join("repo/.git/HEAD"), "ref: refs/heads/dev\n").unwrap();
        assert_eq!(
            current_branch(&root.join("repo/src/deep")).as_deref(),
            Some("dev")
        );

        // worktree: .git is a file pointing elsewhere
        fs::create_dir_all(root.join("wt-data")).unwrap();
        fs::write(root.join("wt-data/HEAD"), "ref: refs/heads/wt\n").unwrap();
        fs::create_dir_all(root.join("wt")).unwrap();
        fs::write(root.join("wt/.git"), "gitdir: ../wt-data\n").unwrap();
        assert_eq!(current_branch(&root.join("wt")).as_deref(), Some("wt"));

        fs::remove_dir_all(&root).unwrap();
    }
}
