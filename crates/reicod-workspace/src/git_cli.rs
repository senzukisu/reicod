//! Branches, stashes and worktrees through the `git` command line.
//! Reading HEAD for the title bar stays in `git.rs`, which needs no process.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub is_current: bool,
    pub author: String,
    /// Unix time of the last commit.
    pub time: i64,
    pub short_sha: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stash {
    pub index: usize,
    pub time: i64,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    pub short_sha: String,
    /// `None` when detached.
    pub branch: Option<String>,
    pub is_main: bool,
}

#[derive(Debug)]
pub struct GitError(pub String);

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GitError {}

impl From<io::Error> for GitError {
    fn from(err: io::Error) -> Self {
        GitError(format!("git: {err}"))
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String, GitError> {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window flashing up from a GUI app
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("git failed")
            .trim()
            .trim_start_matches("fatal: ")
            .trim_start_matches("error: ")
            .to_owned();
        Err(GitError(message))
    }
}

/// The file as it is in the last commit; `None` if it isn't in git.
pub fn head_text(file: &Path) -> Option<String> {
    let dir = file.parent()?;
    let name = file.file_name()?.to_string_lossy();
    git(dir, &["show", &format!("HEAD:./{name}")]).ok()
}

/// Local branches, most recently committed first.
pub fn branches(root: &Path) -> Result<Vec<Branch>, GitError> {
    let out = git(
        root,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "refs/heads",
            "--format=%(HEAD)%00%(refname:short)%00%(authorname)%00%(committerdate:unix)%00%(objectname:short)%00%(subject)",
        ],
    )?;
    Ok(out
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\0');
            Some(Branch {
                is_current: f.next()? == "*",
                name: f.next()?.to_owned(),
                author: f.next()?.to_owned(),
                time: f.next()?.parse().unwrap_or(0),
                short_sha: f.next()?.to_owned(),
                subject: f.next().unwrap_or("").to_owned(),
            })
        })
        .collect())
}

pub fn switch_branch(root: &Path, name: &str) -> Result<(), GitError> {
    git(root, &["switch", name]).map(drop)
}

pub fn create_branch(root: &Path, name: &str) -> Result<(), GitError> {
    git(root, &["switch", "-c", name]).map(drop)
}

pub fn stashes(root: &Path) -> Result<Vec<Stash>, GitError> {
    let out = git(root, &["stash", "list", "--format=%ct%x00%s"])?;
    Ok(out
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let (time, message) = line.split_once('\0')?;
            Some(Stash {
                index,
                time: time.parse().unwrap_or(0),
                message: message.to_owned(),
            })
        })
        .collect())
}

pub fn stash_pop(root: &Path, index: usize) -> Result<(), GitError> {
    git(root, &["stash", "pop", &format!("stash@{{{index}}}")]).map(drop)
}

pub fn worktrees(root: &Path) -> Result<Vec<Worktree>, GitError> {
    let out = git(root, &["worktree", "list", "--porcelain"])?;
    Ok(parse_worktrees(&out))
}

fn parse_worktrees(out: &str) -> Vec<Worktree> {
    let mut list = Vec::new();
    for block in out.split("\n\n").filter(|b| !b.trim().is_empty()) {
        let mut path = None;
        let mut sha = String::new();
        let mut branch = None;
        for line in block.lines() {
            if let Some(p) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(p));
            } else if let Some(h) = line.strip_prefix("HEAD ") {
                sha = h.chars().take(7).collect();
            } else if let Some(b) = line.strip_prefix("branch ") {
                branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_owned());
            }
        }
        if let Some(path) = path {
            list.push(Worktree {
                path,
                short_sha: sha,
                branch,
                is_main: list.is_empty(),
            });
        }
    }
    list
}

/// A new worktree next to the main one, on a new branch `name`.
pub fn add_worktree(root: &Path, name: &str) -> Result<PathBuf, GitError> {
    let main = worktrees(root)?
        .into_iter()
        .next()
        .map(|w| w.path)
        .unwrap_or_else(|| root.to_path_buf());
    let folder = main
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repo".into());
    let safe_name: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let path = main.with_file_name(format!("{folder}-{safe_name}"));
    let path_str = path.to_string_lossy().into_owned();
    git(root, &["worktree", "add", "-b", name, &path_str])?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn repo(name: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("reicod-git-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // skip quietly where git isn't installed
        git(&dir, &["init", "-q", "-b", "main"]).ok()?;
        git(&dir, &["config", "user.name", "Test"]).unwrap();
        git(&dir, &["config", "user.email", "test@example.com"]).unwrap();
        git(&dir, &["config", "commit.gpgsign", "false"]).unwrap();
        fs::write(dir.join("a.txt"), "one").unwrap();
        git(&dir, &["add", "."]).unwrap();
        git(&dir, &["commit", "-q", "-m", "First commit"]).unwrap();
        Some(dir)
    }

    #[test]
    fn branches_switch_and_create() {
        let Some(dir) = repo("branches") else { return };
        create_branch(&dir, "feature").unwrap();
        let list = branches(&dir).unwrap();
        assert_eq!(list.len(), 2);
        let feature = list.iter().find(|b| b.name == "feature").unwrap();
        assert!(feature.is_current);
        assert_eq!(feature.author, "Test");
        assert_eq!(feature.subject, "First commit");
        assert!(feature.time > 0);

        switch_branch(&dir, "main").unwrap();
        assert!(branches(&dir)
            .unwrap()
            .iter()
            .any(|b| b.name == "main" && b.is_current));
        let err = switch_branch(&dir, "nope").unwrap_err();
        assert!(!err.0.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stash_list_and_pop() {
        let Some(dir) = repo("stash") else { return };
        fs::write(dir.join("a.txt"), "changed").unwrap();
        git(&dir, &["stash", "push", "-q", "-m", "wip"]).unwrap();
        let list = stashes(&dir).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].message.contains("wip"));
        stash_pop(&dir, 0).unwrap();
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "changed");
        assert!(stashes(&dir).unwrap().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn worktree_add_and_list() {
        let Some(dir) = repo("worktree") else { return };
        let path = add_worktree(&dir, "try/this").unwrap();
        let list = worktrees(&dir).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].is_main);
        assert_eq!(list[1].branch.as_deref(), Some("try/this"));
        assert!(path.join("a.txt").is_file());
        git(
            &dir,
            &["worktree", "remove", "--force", &path.to_string_lossy()],
        )
        .unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn parses_porcelain() {
        let out = "worktree C:/a\nHEAD 0123456789\nbranch refs/heads/main\n\nworktree C:/b\nHEAD abcdef0123\ndetached\n";
        let list = parse_worktrees(out);
        assert_eq!(list[0].branch.as_deref(), Some("main"));
        assert_eq!(list[0].short_sha, "0123456");
        assert_eq!(list[1].branch, None);
        assert!(!list[1].is_main);
    }
}
