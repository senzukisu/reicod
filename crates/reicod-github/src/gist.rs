//! Gists and the notes repository: what sync and publishing talk to.
//!
//! A published note is a secret gist whose description has `#reicod`; its
//! `.md` files are the note, and the website opens it by its link only.
//! Settings live in a secret gist described "ReiCod settings". Notes shared between computers live in a private repository.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::{agent, Error};

/// Marks a published note for the website.
pub const NOTE_TAG: &str = "#reicod";
/// Description of the secret gist with the settings.
pub const SETTINGS_DESCRIPTION: &str = "ReiCod settings";
/// The private repository with the synced notes.
pub const NOTES_REPO: &str = "reicod-notes";
pub const SITE_NOTE_URL: &str = "https://senzukisu.github.io/reicod/note.html?g=";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GistFile {
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub raw_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Gist {
    pub id: String,
    #[serde(default)]
    pub description: Option<String>,
    pub public: bool,
    /// ISO 8601, changes with every edit.
    pub updated_at: String,
    pub html_url: String,
    #[serde(default)]
    pub files: BTreeMap<String, GistFile>,
}

impl Gist {
    /// A file's text; `None` when the gist doesn't have it.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.files.get(name)?.content.as_deref()
    }
}

/// Where the website shows a published note.
pub fn note_url(gist_id: &str) -> String {
    format!("{SITE_NOTE_URL}{gist_id}")
}

/// The description of a published note: its title and the tag.
pub fn note_description(title: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        NOTE_TAG.to_owned()
    } else {
        format!("{title} {NOTE_TAG}")
    }
}

/// Gist file names can't have folders; a note keeps its own name.
pub fn gist_file_name(path: &std::path::Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "note.md".into());
    if name.to_ascii_lowercase().ends_with(".md") {
        name
    } else {
        format!("{name}.md")
    }
}

/// What the token may do, from the `X-OAuth-Scopes` header. `None` when the
/// header is missing (fine-grained and app tokens don't send it).
pub fn scopes(token: &str) -> Result<Option<Vec<String>>, Error> {
    let response = agent()
        .get("https://api.github.com/user")
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .call()?;
    Ok(response
        .headers()
        .get("x-oauth-scopes")
        .and_then(|v| v.to_str().ok())
        .map(parse_scopes))
}

pub fn parse_scopes(header: &str) -> Vec<String> {
    header
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Whether gists can be written: an explicit `gist` scope, or no header at all.
pub fn can_write_gists(scopes: &Option<Vec<String>>) -> bool {
    scopes
        .as_ref()
        .is_none_or(|s| s.iter().any(|s| s == "gist"))
}

fn get(token: &str, url: &str) -> Result<Value, Error> {
    Ok(agent()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .call()?
        .body_mut()
        .with_config()
        .limit(20 * 1024 * 1024)
        .read_json::<Value>()?)
}

fn send(token: &str, method: &str, url: &str, body: &Value) -> Result<Value, Error> {
    let agent = agent();
    let request = match method {
        "POST" => agent.post(url),
        _ => agent.patch(url),
    };
    Ok(request
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(body)?
        .body_mut()
        .with_config()
        .limit(20 * 1024 * 1024)
        .read_json::<Value>()?)
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, Error> {
    serde_json::from_value(value).map_err(|e| Error(format!("unexpected answer from GitHub: {e}")))
}

/// The user's gists, newest first, without file contents.
pub fn list_gists(token: &str) -> Result<Vec<Gist>, Error> {
    let mut all = Vec::new();
    for page in 1..=10 {
        let url = format!("https://api.github.com/gists?per_page=100&page={page}");
        let gists: Vec<Gist> = parse(get(token, &url)?)?;
        let done = gists.len() < 100;
        all.extend(gists);
        if done {
            break;
        }
    }
    Ok(all)
}

/// One gist with its files; big files that came back cut are read in full.
pub fn get_gist(token: &str, id: &str) -> Result<Gist, Error> {
    let mut gist: Gist = parse(get(token, &format!("https://api.github.com/gists/{id}"))?)?;
    for file in gist.files.values_mut() {
        if file.truncated {
            if let Some(url) = &file.raw_url {
                let text = agent()
                    .get(url)
                    .call()?
                    .body_mut()
                    .with_config()
                    .limit(20 * 1024 * 1024)
                    .read_to_string()?;
                file.content = Some(text);
                file.truncated = false;
            }
        }
    }
    Ok(gist)
}

/// `files`: name → text, or `None` to delete that file (only when updating).
pub fn files_json(files: &[(String, Option<String>)]) -> Value {
    let mut map = Map::new();
    for (name, text) in files {
        let value = match text {
            Some(text) => json!({ "content": text }),
            None => Value::Null,
        };
        map.insert(name.clone(), value);
    }
    Value::Object(map)
}

pub fn create_gist(
    token: &str,
    description: &str,
    public: bool,
    files: &[(String, String)],
) -> Result<Gist, Error> {
    let files: Vec<_> = files
        .iter()
        .map(|(n, t)| (n.clone(), Some(t.clone())))
        .collect();
    let body = json!({
        "description": description,
        "public": public,
        "files": files_json(&files),
    });
    parse(send(token, "POST", "https://api.github.com/gists", &body)?)
}

pub fn update_gist(
    token: &str,
    id: &str,
    description: &str,
    files: &[(String, Option<String>)],
) -> Result<Gist, Error> {
    let body = json!({ "description": description, "files": files_json(files) });
    parse(send(
        token,
        "PATCH",
        &format!("https://api.github.com/gists/{id}"),
        &body,
    )?)
}

pub fn delete_gist(token: &str, id: &str) -> Result<(), Error> {
    agent()
        .delete(&format!("https://api.github.com/gists/{id}"))
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .call()?;
    Ok(())
}

/// The notes repository of `login`, made private on first use.
/// Returns its HTTPS clone address.
pub fn ensure_notes_repo(token: &str, login: &str) -> Result<String, Error> {
    let url = format!("https://api.github.com/repos/{login}/{NOTES_REPO}");
    match get(token, &url) {
        Ok(repo) => {
            return repo["clone_url"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| Error("no clone_url".into()))
        }
        Err(Error(e)) if e.contains("404") => {}
        Err(e) => return Err(e),
    }
    let body = json!({
        "name": NOTES_REPO,
        "private": true,
        "description": "Notes synced by ReiCod",
        "auto_init": false,
    });
    let repo = send(token, "POST", "https://api.github.com/user/repos", &body)?;
    repo["clone_url"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Error("no clone_url".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn reads_a_gist() {
        let gist: Gist = serde_json::from_str(
            r##"{"id":"abc","description":"Шпаргалка #reicod","public":true,
                "updated_at":"2026-12-17T10:00:00Z","html_url":"https://gist.github.com/abc",
                "files":{"Note.md":{"filename":"Note.md","content":"# Hi","truncated":false,
                "raw_url":"https://x"}},"owner":{"login":"a"}}"##,
        )
        .unwrap();
        assert_eq!(gist.text("Note.md"), Some("# Hi"));
        assert_eq!(gist.text("Other.md"), None);
        // the list leaves the content out
        let listed: Gist = serde_json::from_str(
            r#"{"id":"x","description":null,"public":false,"updated_at":"t","html_url":"h",
                "files":{"settings.toml":{"filename":"settings.toml","raw_url":"r"}}}"#,
        )
        .unwrap();
        assert_eq!(listed.text("settings.toml"), None);
    }

    #[test]
    fn names_and_descriptions() {
        assert_eq!(
            note_description("  Borrow checker "),
            "Borrow checker #reicod"
        );
        assert_eq!(note_description(""), "#reicod");
        assert_eq!(
            gist_file_name(Path::new("notes/Rust/Borrow.md")),
            "Borrow.md"
        );
        assert_eq!(
            gist_file_name(Path::new("a/Plan.markdown")),
            "Plan.markdown.md"
        );
        assert_eq!(
            note_url("abc"),
            "https://senzukisu.github.io/reicod/note.html?g=abc"
        );
    }

    #[test]
    fn files_body() {
        let body = files_json(&[
            ("a.md".into(), Some("text".into())),
            ("gone.md".into(), None),
        ]);
        assert_eq!(body["a.md"]["content"], "text");
        assert!(body["gone.md"].is_null());
    }

    #[test]
    fn scope_header() {
        let s = Some(parse_scopes("gist, read:user, repo"));
        assert!(can_write_gists(&s));
        assert!(!can_write_gists(&Some(parse_scopes("read:user, repo"))));
        assert!(can_write_gists(&None));
        assert!(parse_scopes("").is_empty());
    }
}
