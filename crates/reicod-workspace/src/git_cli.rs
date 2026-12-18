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

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String, GitError> {
    run(command(root, args), None)
}

/// Like `git`, with extra environment variables (credentials, identity).
pub(crate) fn git_env(
    root: &Path,
    args: &[&str],
    env: &[(String, String)],
) -> Result<String, GitError> {
    let mut command = command(root, args);
    command.envs(env.iter().map(|(k, v)| (k, v)));
    run(command, None)
}

/// Like `git`, with `input` written to its stdin.
pub(crate) fn git_with_input(root: &Path, args: &[&str], input: &str) -> Result<String, GitError> {
    run(command(root, args), Some(input))
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    // a password prompt would wait forever with no terminal to type in;
    // credential helpers with their own window still work
    command.env("GIT_TERMINAL_PROMPT", "0");
    // Git Credential Manager can wait for a window nobody sees; and a stalled
    // connection gives up after half a minute instead of hanging the panel
    command.env("GCM_INTERACTIVE", "never");
    command.env("GIT_HTTP_LOW_SPEED_LIMIT", "1000");
    command.env("GIT_HTTP_LOW_SPEED_TIME", "30");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window flashing up from a GUI app
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run(mut command: Command, input: Option<&str>) -> Result<String, GitError> {
    use std::io::Write;
    use std::process::Stdio;
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(input.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let message = stderr
            .lines()
            .chain(stdout.lines())
            .find(|l| !l.trim().is_empty() && !l.starts_with("hint:"))
            .unwrap_or("git failed")
            .trim()
            .trim_start_matches("fatal: ")
            .trim_start_matches("error: ")
            .to_owned();
        Err(GitError(message))
    }
}

/// Who last changed a line, from `git blame`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blame {
    pub author: String,
    /// Unix seconds.
    pub time: i64,
    pub summary: String,
    /// The line isn't committed yet.
    pub uncommitted: bool,
}

/// Blames one 0-based line of `file` as it is now: `contents` is the unsaved
/// text, so line numbers match the editor even before saving.
pub fn blame_line(file: &Path, line: usize, contents: &str) -> Result<Blame, GitError> {
    use std::io::Write;
    use std::process::Stdio;

    let dir = file.parent().unwrap_or(Path::new("."));
    let name = file.file_name().unwrap_or_default();
    let range = format!("{0},{0}", line + 1);
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args([
            "blame",
            "--porcelain",
            "-L",
            &range,
            "--contents",
            "-",
            "--",
        ])
        .arg(name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // git may stop reading early; a broken pipe isn't an error here
        let _ = stdin.write_all(contents.as_bytes());
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(GitError(
            stderr
                .lines()
                .next()
                .unwrap_or("git blame failed")
                .trim()
                .to_owned(),
        ));
    }
    parse_blame(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| GitError("git blame: unexpected output".to_owned()))
}

/// Reads the first entry of `git blame --porcelain`.
pub fn parse_blame(porcelain: &str) -> Option<Blame> {
    let mut lines = porcelain.lines();
    let hash = lines.next()?.split(' ').next()?;
    let mut blame = Blame {
        author: String::new(),
        time: 0,
        summary: String::new(),
        uncommitted: hash.chars().all(|c| c == '0'),
    };
    for line in lines {
        if line.starts_with('\t') {
            break;
        }
        if let Some(author) = line.strip_prefix("author ") {
            blame.author = author.to_owned();
        } else if let Some(time) = line.strip_prefix("author-time ") {
            blame.time = time.trim().parse().unwrap_or(0);
        } else if let Some(summary) = line.strip_prefix("summary ") {
            blame.summary = summary.to_owned();
        }
    }
    Some(blame)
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

    #[test]
    fn reads_blame() {
        let out = "1c2b3a4d 3 3 1\nauthor Senzuki\nauthor-mail <x>\nauthor-time 1765000000\nauthor-tz +0300\nsummary Notes: wiki links\nfilename a.md\n\tthe line\n";
        let b = parse_blame(out).unwrap();
        assert_eq!(b.author, "Senzuki");
        assert_eq!(b.time, 1765000000);
        assert_eq!(b.summary, "Notes: wiki links");
        assert!(!b.uncommitted);
        let mine = parse_blame(
            "0000000000000000000000000000000000000000 1 1 1\nauthor Not Committed Yet\n\tx\n",
        )
        .unwrap();
        assert!(mine.uncommitted);
        assert!(parse_blame("").is_none());
    }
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
