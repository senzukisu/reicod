//! What the git panel shows and does: changed files, staging, commits,
//! history, merge conflicts and the upstream. Everything goes through the
//! `git` command, so it behaves exactly like the terminal.

use std::path::Path;

use crate::git_cli::{git, git_env, git_with_input, GitError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Untracked,
    /// Both sides changed it in a merge, rebase or stash pop.
    Conflict,
}

impl Kind {
    /// One letter, as git and most editors show it.
    pub fn letter(self) -> &'static str {
        match self {
            Kind::Added => "A",
            Kind::Modified => "M",
            Kind::Deleted => "D",
            Kind::Renamed => "R",
            Kind::Untracked => "U",
            Kind::Conflict => "!",
        }
    }
}

/// One changed file. A file can be both staged and changed again after that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Relative to the repository, with `/`.
    pub path: String,
    /// The old path of a rename.
    pub from: Option<String>,
    pub staged: Option<Kind>,
    pub unstaged: Option<Kind>,
}

impl Change {
    pub fn is_conflict(&self) -> bool {
        self.unstaged == Some(Kind::Conflict)
    }
}

/// The repository as the panel needs it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub changes: Vec<Change>,
    /// `None` without an upstream.
    pub ahead_behind: Option<(usize, usize)>,
    pub upstream: Option<String>,
    /// A merge stopped on conflicts: the message git prepared for its commit.
    pub merging: Option<String>,
    /// There is no commit yet.
    pub unborn: bool,
}

impl Status {
    pub fn staged(&self) -> impl Iterator<Item = &Change> {
        self.changes.iter().filter(|c| c.staged.is_some())
    }

    pub fn unstaged(&self) -> impl Iterator<Item = &Change> {
        self.changes
            .iter()
            .filter(|c| c.unstaged.is_some() && !c.is_conflict())
    }

    pub fn conflicts(&self) -> impl Iterator<Item = &Change> {
        self.changes.iter().filter(|c| c.is_conflict())
    }
}

pub fn status(root: &Path) -> Result<Status, GitError> {
    let out = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--branch",
            "--untracked-files=all",
        ],
    )?;
    let mut status = parse_status(&out);
    status.merging = git_dir(root)
        .filter(|dir| dir.join("MERGE_HEAD").is_file())
        .map(|dir| merge_message(&dir));
    Ok(status)
}

fn git_dir(root: &Path) -> Option<std::path::PathBuf> {
    let out = git(root, &["rev-parse", "--absolute-git-dir"]).ok()?;
    Some(std::path::PathBuf::from(out.trim()))
}

/// MERGE_MSG without git's `#` comment lines.
fn merge_message(git_dir: &Path) -> String {
    std::fs::read_to_string(git_dir.join("MERGE_MSG"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// `git status --porcelain=v1 -z --branch`.
pub fn parse_status(out: &str) -> Status {
    let mut status = Status::default();
    let mut fields = out.split('\0').filter(|f| !f.is_empty());
    while let Some(field) = fields.next() {
        if let Some(branch) = field.strip_prefix("## ") {
            parse_branch_line(branch, &mut status);
            continue;
        }
        if field.len() < 4 {
            continue;
        }
        let (x, y) = (field.as_bytes()[0], field.as_bytes()[1]);
        let path = field[3..].to_owned();
        // a rename is followed by its old path
        let from = if x == b'R' || x == b'C' {
            fields.next().map(str::to_owned)
        } else {
            None
        };
        let conflict = matches!((x, y), (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D'));
        let change = if conflict {
            Change {
                path,
                from,
                staged: None,
                unstaged: Some(Kind::Conflict),
            }
        } else if x == b'?' {
            Change {
                path,
                from,
                staged: None,
                unstaged: Some(Kind::Untracked),
            }
        } else if x == b'!' {
            continue;
        } else {
            Change {
                path,
                from,
                staged: kind(x),
                unstaged: kind(y),
            }
        };
        status.changes.push(change);
    }
    status.changes.sort_by_key(|c| c.path.to_lowercase());
    status
}

fn kind(code: u8) -> Option<Kind> {
    match code {
        b'A' => Some(Kind::Added),
        b'M' | b'T' => Some(Kind::Modified),
        b'D' => Some(Kind::Deleted),
        b'R' | b'C' => Some(Kind::Renamed),
        _ => None,
    }
}

/// `main...origin/main [ahead 1, behind 2]`, or `No commits yet on main`.
fn parse_branch_line(line: &str, status: &mut Status) {
    if line.starts_with("No commits yet") || line.starts_with("Initial commit") {
        status.unborn = true;
        return;
    }
    let (names, counts) = match line.split_once(" [") {
        Some((names, counts)) => (names, Some(counts.trim_end_matches(']'))),
        None => (line, None),
    };
    let Some((_, upstream)) = names.split_once("...") else {
        return;
    };
    status.upstream = Some(upstream.to_owned());
    let (mut ahead, mut behind) = (0, 0);
    if let Some(counts) = counts {
        if counts == "gone" {
            status.upstream = None;
            return;
        }
        for part in counts.split(", ") {
            if let Some(n) = part.strip_prefix("ahead ") {
                ahead = n.parse().unwrap_or(0);
            } else if let Some(n) = part.strip_prefix("behind ") {
                behind = n.parse().unwrap_or(0);
            }
        }
    }
    status.ahead_behind = Some((ahead, behind));
}

pub fn stage(root: &Path, paths: &[&str]) -> Result<(), GitError> {
    let mut args = vec!["add", "-A", "--"];
    args.extend_from_slice(paths);
    git(root, &args).map(drop)
}

pub fn stage_all(root: &Path) -> Result<(), GitError> {
    git(root, &["add", "-A"]).map(drop)
}

pub fn unstage(root: &Path, paths: &[&str], unborn: bool) -> Result<(), GitError> {
    // before the first commit there's no HEAD to reset to
    let mut args = if unborn {
        vec!["rm", "-q", "--cached", "-r", "--"]
    } else {
        vec!["reset", "-q", "--"]
    };
    args.extend_from_slice(paths);
    git(root, &args).map(drop)
}

/// Throws away the unstaged changes of a file; a new file is deleted.
pub fn discard(root: &Path, change: &Change) -> Result<(), GitError> {
    if change.unstaged == Some(Kind::Untracked) {
        std::fs::remove_file(root.join(&change.path))?;
        return Ok(());
    }
    git(root, &["checkout", "--", &change.path]).map(drop)
}

/// Settles a conflict with one side's version and stages it.
pub fn take_side(root: &Path, path: &str, ours: bool) -> Result<(), GitError> {
    let side = if ours { "--ours" } else { "--theirs" };
    git(root, &["checkout", side, "--", path])?;
    stage(root, &[path])
}

pub fn abort_merge(root: &Path) -> Result<(), GitError> {
    git(root, &["merge", "--abort"]).map(drop)
}

/// Commits what is staged. The message goes through stdin, so any text is fine.
pub fn commit(root: &Path, message: &str, amend: bool) -> Result<(), GitError> {
    let mut args = vec!["commit", "-q", "-F", "-"];
    if amend {
        args.push("--amend");
    }
    git_with_input(root, &args, message).map(drop)
}

/// The message of the last commit, for amending.
pub fn last_message(root: &Path) -> Option<String> {
    git(root, &["log", "-1", "--format=%B"])
        .ok()
        .map(|m| m.trim().to_owned())
}

/// `env` carries credentials, like [`crate::notes_sync::github_env`].
pub fn push(root: &Path, set_upstream: bool, env: &[(String, String)]) -> Result<(), GitError> {
    if set_upstream {
        git_env(root, &["push", "-u", "origin", "HEAD"], env).map(drop)
    } else {
        git_env(root, &["push"], env).map(drop)
    }
}

pub fn pull(root: &Path, env: &[(String, String)]) -> Result<(), GitError> {
    git_env(root, &["pull", "--ff-only"], env).map(drop)
}

pub fn fetch(root: &Path, env: &[(String, String)]) -> Result<(), GitError> {
    git_env(root, &["fetch", "--prune"], env).map(drop)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    /// Unix time.
    pub time: i64,
    pub subject: String,
    /// Branches and tags pointing here, like `HEAD -> main, origin/main`.
    pub refs: String,
}

pub fn log(root: &Path, limit: usize) -> Result<Vec<Commit>, GitError> {
    let n = format!("-n{limit}");
    let out = git(
        root,
        &["log", &n, "--format=%H%x1f%h%x1f%an%x1f%at%x1f%s%x1f%D%x1e"],
    )?;
    Ok(parse_log(&out))
}

fn parse_log(out: &str) -> Vec<Commit> {
    out.split('\x1e')
        .filter_map(|record| {
            let mut f = record.trim_start_matches('\n').split('\x1f');
            Some(Commit {
                sha: f.next().filter(|s| !s.is_empty())?.to_owned(),
                short_sha: f.next()?.to_owned(),
                author: f.next()?.to_owned(),
                time: f.next()?.parse().unwrap_or(0),
                subject: f.next()?.to_owned(),
                refs: f.next().unwrap_or("").trim().to_owned(),
            })
        })
        .collect()
}

/// The files a commit changed, as (kind, path).
pub fn commit_files(root: &Path, sha: &str) -> Result<Vec<(Kind, String)>, GitError> {
    let out = git(
        root,
        &[
            "show",
            "--name-status",
            "--format=",
            "-z",
            "--no-renames",
            sha,
        ],
    )?;
    let mut fields = out.split('\0').filter(|f| !f.trim().is_empty());
    let mut files = Vec::new();
    while let (Some(code), Some(path)) = (fields.next(), fields.next()) {
        let kind = kind(code.trim().as_bytes()[0]).unwrap_or(Kind::Modified);
        files.push((kind, path.to_owned()));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn parses_porcelain_status() {
        let out = "## main...origin/main [ahead 2, behind 1]\0M  a.rs\0 M b.rs\0MM c.rs\0?? new.txt\0R  new.rs\0old.rs\0UU both.rs\0";
        let status = parse_status(out);
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        assert_eq!(status.ahead_behind, Some((2, 1)));
        let staged: Vec<_> = status.staged().map(|c| c.path.as_str()).collect();
        assert_eq!(staged, ["a.rs", "c.rs", "new.rs"]);
        let unstaged: Vec<_> = status.unstaged().map(|c| c.path.as_str()).collect();
        assert_eq!(unstaged, ["b.rs", "c.rs", "new.txt"]);
        let renamed = status.changes.iter().find(|c| c.path == "new.rs").unwrap();
        assert_eq!(renamed.from.as_deref(), Some("old.rs"));
        assert_eq!(renamed.staged, Some(Kind::Renamed));
        let conflicts: Vec<_> = status.conflicts().map(|c| c.path.as_str()).collect();
        assert_eq!(conflicts, ["both.rs"]);
    }

    #[test]
    fn parses_branch_lines() {
        assert!(parse_status("## No commits yet on main\0").unborn);
        let plain = parse_status("## main\0");
        assert_eq!(plain.upstream, None);
        let even = parse_status("## main...origin/main\0");
        assert_eq!(even.ahead_behind, Some((0, 0)));
        let gone = parse_status("## main...origin/main [gone]\0");
        assert_eq!(gone.upstream, None);
    }

    #[test]
    fn parses_log() {
        let out = "abc123\x1fabc\x1fSenzuki\x1f1765000000\x1fFirst\x1fHEAD -> main\x1e\nfff\x1ff\x1fA\x1f1\x1fSecond: with \x1f\x1e\n";
        let log = parse_log(out);
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].refs, "HEAD -> main");
        assert_eq!(log[1].subject, "Second: with ");
        assert_eq!(log[1].refs, "");
    }

    fn repo(name: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("reicod-gitp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]).ok()?;
        git(&dir, &["config", "user.name", "Test"]).unwrap();
        git(&dir, &["config", "user.email", "test@example.com"]).unwrap();
        git(&dir, &["config", "commit.gpgsign", "false"]).unwrap();
        git(&dir, &["config", "core.autocrlf", "false"]).unwrap();
        Some(dir)
    }

    #[test]
    fn stage_commit_and_history() {
        let Some(dir) = repo("commit") else { return };
        fs::write(dir.join("a.txt"), "one\n").unwrap();
        assert!(status(&dir).unwrap().unborn);
        stage(&dir, &["a.txt"]).unwrap();
        unstage(&dir, &["a.txt"], true).unwrap();
        assert_eq!(status(&dir).unwrap().staged().count(), 0);
        stage_all(&dir).unwrap();
        commit(&dir, "First \"quoted\" commit\n\nwith a body", false).unwrap();

        fs::write(dir.join("a.txt"), "two\n").unwrap();
        fs::write(dir.join("b.txt"), "new\n").unwrap();
        let s = status(&dir).unwrap();
        assert!(!s.unborn);
        assert_eq!(s.unstaged().count(), 2);
        stage(&dir, &["a.txt"]).unwrap();
        unstage(&dir, &["a.txt"], false).unwrap();
        stage(&dir, &["a.txt"]).unwrap();
        commit(&dir, "Second", false).unwrap();
        commit(&dir, "Second, reworded", true).unwrap();
        assert_eq!(last_message(&dir).as_deref(), Some("Second, reworded"));

        let log = log(&dir, 10).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[1].subject, "First \"quoted\" commit");
        assert!(log[0].refs.contains("main"));
        let files = commit_files(&dir, &log[0].sha).unwrap();
        assert_eq!(files, [(Kind::Modified, "a.txt".to_owned())]);

        // b.txt is still new; discarding deletes it
        let s = status(&dir).unwrap();
        let b = s.changes.iter().find(|c| c.path == "b.txt").unwrap();
        discard(&dir, b).unwrap();
        assert!(!dir.join("b.txt").exists());
        fs::write(dir.join("a.txt"), "three\n").unwrap();
        let s = status(&dir).unwrap();
        discard(&dir, &s.changes[0]).unwrap();
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "two\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn conflicts_and_merge() {
        let Some(dir) = repo("merge") else { return };
        fs::write(dir.join("a.txt"), "base\n").unwrap();
        stage_all(&dir).unwrap();
        commit(&dir, "Base", false).unwrap();
        git(&dir, &["checkout", "-q", "-b", "other"]).unwrap();
        fs::write(dir.join("a.txt"), "theirs\n").unwrap();
        commit_all(&dir, "Theirs");
        git(&dir, &["checkout", "-q", "main"]).unwrap();
        fs::write(dir.join("a.txt"), "ours\n").unwrap();
        commit_all(&dir, "Ours");
        assert!(git(&dir, &["merge", "other"]).is_err());

        let s = status(&dir).unwrap();
        assert_eq!(s.conflicts().count(), 1);
        assert!(s.merging.as_deref().unwrap().contains("other"));
        take_side(&dir, "a.txt", false).unwrap();
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "theirs\n");
        let s = status(&dir).unwrap();
        assert_eq!(s.conflicts().count(), 0);
        abort_merge(&dir).unwrap();
        let s = status(&dir).unwrap();
        assert!(s.merging.is_none());
        assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "ours\n");
        fs::remove_dir_all(dir).unwrap();
    }

    fn commit_all(dir: &Path, message: &str) {
        stage_all(dir).unwrap();
        commit(dir, message, false).unwrap();
    }
}
