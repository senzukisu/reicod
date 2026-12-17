//! Keeping a notes folder the same on every computer through a private git
//! repository: commit what changed here, merge what came from elsewhere, push.
//! A conflict is left for the git panel, like any other merge.

use std::path::Path;

use crate::git_cli::{git_env, GitError};

/// Who the sync commits are from, and the token for GitHub.
#[derive(Debug, Clone)]
pub struct Auth {
    pub name: String,
    pub email: String,
    /// `None` for a remote that needs no sign-in (tests use a local folder).
    pub token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    UpToDate,
    Synced {
        pulled: bool,
        pushed: bool,
    },
    /// Both computers changed the same lines; these files need a look.
    Conflicts(Vec<String>),
}

const BRANCH: &str = "main";

fn env(auth: &Auth) -> Vec<(String, String)> {
    let mut env = vec![
        ("GIT_AUTHOR_NAME".to_owned(), auth.name.clone()),
        ("GIT_AUTHOR_EMAIL".to_owned(), auth.email.clone()),
        ("GIT_COMMITTER_NAME".to_owned(), auth.name.clone()),
        ("GIT_COMMITTER_EMAIL".to_owned(), auth.email.clone()),
    ];
    if let Some(token) = &auth.token {
        // in the environment rather than the command line or .git/config, so
        // the token isn't written anywhere; no credential window either
        let basic = base64(format!("x-access-token:{token}").as_bytes());
        env.extend([
            ("GIT_CONFIG_COUNT".to_owned(), "2".to_owned()),
            (
                "GIT_CONFIG_KEY_0".to_owned(),
                "http.https://github.com/.extraheader".to_owned(),
            ),
            (
                "GIT_CONFIG_VALUE_0".to_owned(),
                format!("AUTHORIZATION: basic {basic}"),
            ),
            (
                "GIT_CONFIG_KEY_1".to_owned(),
                "credential.helper".to_owned(),
            ),
            ("GIT_CONFIG_VALUE_1".to_owned(), String::new()),
        ]);
    }
    env
}

/// One round: commit local changes, bring in the remote ones, push.
pub fn sync(folder: &Path, remote: &str, auth: &Auth) -> Result<Outcome, GitError> {
    let env = env(auth);
    let git = |args: &[&str]| git_env(folder, args, &env);
    std::fs::create_dir_all(folder)?;

    if !folder.join(".git").exists() {
        git(&["init", "-q", "-b", BRANCH])?;
        git(&["remote", "add", "origin", remote])?;
    } else {
        let current = git(&["remote", "get-url", "origin"]).map(|u| u.trim().to_owned());
        match current {
            Ok(url) if url == remote => {}
            Ok(_) => drop(git(&["remote", "set-url", "origin", remote])?),
            Err(_) => drop(git(&["remote", "add", "origin", remote])?),
        }
    }

    // a merge from an earlier round that stopped on conflicts
    if folder.join(".git/MERGE_HEAD").exists() {
        let conflicts = conflicted(folder, &env)?;
        if !conflicts.is_empty() {
            return Ok(Outcome::Conflicts(conflicts));
        }
        git(&["add", "-A"])?;
        git(&["commit", "-q", "--no-edit"])?;
    }

    git(&["add", "-A"])?;
    if !git(&["status", "--porcelain"])?.trim().is_empty() {
        let message = format!("Notes from {}", computer_name());
        git(&["commit", "-q", "-m", &message])?;
    }

    git(&["fetch", "-q", "origin"])?;
    let remote_ref = format!("refs/remotes/origin/{BRANCH}");
    let has_remote = git(&["rev-parse", "--verify", "-q", &remote_ref]).is_ok();
    let head_before = git(&["rev-parse", "--verify", "-q", "HEAD"])
        .ok()
        .map(|h| h.trim().to_owned());

    if has_remote {
        match &head_before {
            // nothing here yet: just take the remote
            None => {
                git(&["reset", "-q", "--hard", &format!("origin/{BRANCH}")])?;
            }
            Some(_) => {
                let merged = git(&[
                    "merge",
                    "-q",
                    "--no-edit",
                    "--allow-unrelated-histories",
                    &format!("origin/{BRANCH}"),
                ]);
                if merged.is_err() {
                    let conflicts = conflicted(folder, &env)?;
                    if !conflicts.is_empty() {
                        return Ok(Outcome::Conflicts(conflicts));
                    }
                    merged?;
                }
            }
        }
    }

    let head_after = git(&["rev-parse", "--verify", "-q", "HEAD"])
        .ok()
        .map(|h| h.trim().to_owned());
    let pulled = has_remote && head_after != head_before;
    let Some(head) = head_after else {
        // an empty folder and an empty repository
        return Ok(Outcome::UpToDate);
    };
    let remote_head = git(&["rev-parse", "--verify", "-q", &remote_ref])
        .ok()
        .map(|h| h.trim().to_owned());
    let pushed = remote_head.as_deref() != Some(head.as_str());
    if pushed {
        git(&["push", "-q", "-u", "origin", &format!("HEAD:{BRANCH}")])?;
    }
    Ok(if pulled || pushed {
        Outcome::Synced { pulled, pushed }
    } else {
        Outcome::UpToDate
    })
}

fn conflicted(folder: &Path, env: &[(String, String)]) -> Result<Vec<String>, GitError> {
    let out = git_env(folder, &["diff", "--name-only", "--diff-filter=U"], env)?;
    Ok(out.lines().map(str::to_owned).collect())
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "another computer".into())
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_cli::git;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn encodes_base64() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"x-access-token:abc"), "eC1hY2Nlc3MtdG9rZW46YWJj");
    }

    fn auth() -> Auth {
        Auth {
            name: "Test".into(),
            email: "test@example.com".into(),
            token: None,
        }
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reicod-notes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn two_computers() {
        let remote = dir("remote");
        fs::create_dir_all(&remote).unwrap();
        // skip quietly where git isn't installed
        if git(&remote, &["init", "-q", "--bare", "-b", "main"]).is_err() {
            return;
        }
        let url = remote.to_string_lossy().into_owned();
        let (a, b) = (dir("a"), dir("b"));

        // computer A starts the notes
        fs::create_dir_all(a.join("Rust")).unwrap();
        fs::write(a.join("Rust/Borrow.md"), "# Borrow\n").unwrap();
        assert_eq!(
            sync(&a, &url, &auth()).unwrap(),
            Outcome::Synced {
                pulled: false,
                pushed: true
            }
        );
        assert_eq!(sync(&a, &url, &auth()).unwrap(), Outcome::UpToDate);

        // computer B gets them, with its own note too
        fs::create_dir_all(&b).unwrap();
        fs::write(b.join("Ideas.md"), "ideas\n").unwrap();
        let outcome = sync(&b, &url, &auth()).unwrap();
        assert_eq!(
            outcome,
            Outcome::Synced {
                pulled: true,
                pushed: true
            }
        );
        assert!(b.join("Rust/Borrow.md").is_file());

        // and A gets B's
        sync(&a, &url, &auth()).unwrap();
        assert!(a.join("Ideas.md").is_file());

        // both change the same line
        fs::write(a.join("Ideas.md"), "from A\n").unwrap();
        sync(&a, &url, &auth()).unwrap();
        fs::write(b.join("Ideas.md"), "from B\n").unwrap();
        assert_eq!(
            sync(&b, &url, &auth()).unwrap(),
            Outcome::Conflicts(vec!["Ideas.md".into()])
        );
        // still stuck until it's fixed
        assert!(matches!(
            sync(&b, &url, &auth()).unwrap(),
            Outcome::Conflicts(_)
        ));
        fs::write(b.join("Ideas.md"), "from A and B\n").unwrap();
        git(&b, &["add", "Ideas.md"]).unwrap();
        sync(&b, &url, &auth()).unwrap();
        sync(&a, &url, &auth()).unwrap();
        assert_eq!(
            fs::read_to_string(a.join("Ideas.md"))
                .unwrap()
                .replace("\r\n", "\n"),
            "from A and B\n"
        );

        for d in [remote, a, b] {
            let _ = fs::remove_dir_all(d);
        }
    }
}
