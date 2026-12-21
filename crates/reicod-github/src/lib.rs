//! Signing in to GitHub and reading the account.
//!
//! Two ways in:
//! - the OAuth device flow: ReiCod shows a short code, the user enters it on
//!   github.com/login/device, and we poll for the token;
//! - the GitHub CLI: if `gh` is already signed in, its token is reused.
//!
//! Everything here blocks; the app calls it from a background thread.

pub mod gist;
pub mod release;
pub mod sync;

use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

/// Scopes: profile, repositories (the notes repository among them) and gists
/// (published notes, synced settings).
pub const SCOPES: &str = "read:user repo gist";
const USER_AGENT: &str = concat!("ReiCod/", env!("CARGO_PKG_VERSION"));

#[derive(Debug)]
pub struct Error(pub String);

const REJECTED: &str = "token was rejected (401)";

impl Error {
    /// GitHub doesn't accept the token any more, as opposed to being offline.
    pub fn is_rejected(&self) -> bool {
        self.0 == REJECTED
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<ureq::Error> for Error {
    fn from(err: ureq::Error) -> Self {
        Error(match err {
            ureq::Error::StatusCode(401) => REJECTED.into(),
            ureq::Error::StatusCode(code) => format!("GitHub answered {code}"),
            other => other.to_string(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Poll {
    /// The user hasn't entered the code yet.
    Pending,
    /// Polling too often: wait this much longer.
    SlowDown,
    Token(String),
    Denied,
    Expired,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct User {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: String,
    pub html_url: String,
}

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// Step 1 of the device flow.
pub fn request_device_code(client_id: &str) -> Result<DeviceCode, Error> {
    let body = agent()
        .post("https://github.com/login/device/code")
        .header("Accept", "application/json")
        .send_form([("client_id", client_id), ("scope", SCOPES)])?
        .body_mut()
        .read_to_string()?;
    parse_device_code(&body)
}

fn parse_device_code(body: &str) -> Result<DeviceCode, Error> {
    if let Ok(code) = serde_json::from_str::<DeviceCode>(body) {
        return Ok(code);
    }
    Err(Error(
        error_message(body).unwrap_or_else(|| "unexpected answer from GitHub".into()),
    ))
}

/// Step 2, repeated every `interval` seconds.
pub fn poll_token(client_id: &str, device_code: &str) -> Poll {
    let response = agent()
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .send_form([
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ]);
    match response.and_then(|mut r| r.body_mut().read_to_string()) {
        Ok(body) => parse_poll(&body),
        Err(err) => Poll::Failed(Error::from(err).0),
    }
}

fn parse_poll(body: &str) -> Poll {
    #[derive(Deserialize)]
    struct Answer {
        access_token: Option<String>,
        error: Option<String>,
        error_description: Option<String>,
    }
    let Ok(answer) = serde_json::from_str::<Answer>(body) else {
        return Poll::Failed("unexpected answer from GitHub".into());
    };
    if let Some(token) = answer.access_token {
        return Poll::Token(token);
    }
    match answer.error.as_deref() {
        Some("authorization_pending") => Poll::Pending,
        Some("slow_down") => Poll::SlowDown,
        Some("access_denied") => Poll::Denied,
        Some("expired_token") => Poll::Expired,
        _ => Poll::Failed(
            answer
                .error_description
                .or(answer.error)
                .unwrap_or_else(|| "unknown error".into()),
        ),
    }
}

fn error_message(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let text = value
        .get("error_description")
        .or_else(|| value.get("error"))
        .or_else(|| value.get("message"))?;
    text.as_str().map(str::to_owned)
}

pub fn user(token: &str) -> Result<User, Error> {
    let user = agent()
        .get("https://api.github.com/user")
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .call()?
        .body_mut()
        .read_json::<User>()?;
    Ok(user)
}

/// Avatar picture, small enough for the title bar.
pub fn avatar(user: &User) -> Result<Vec<u8>, Error> {
    let separator = if user.avatar_url.contains('?') {
        '&'
    } else {
        '?'
    };
    let url = format!("{}{separator}s=64", user.avatar_url);
    let agent = agent();
    let fetch = || -> Result<Vec<u8>, Error> {
        Ok(agent
            .get(&url)
            .call()?
            .body_mut()
            .with_config()
            .limit(2 * 1024 * 1024)
            .read_to_vec()?)
    };
    // some networks drop most connections to the avatar host, but not all
    let mut result = fetch();
    for attempt in 1..AVATAR_ATTEMPTS {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(300 * attempt as u64));
        result = fetch();
    }
    result
}

const AVATAR_ATTEMPTS: usize = 6;

/// Token of the GitHub CLI, if it's installed and signed in.
pub fn gh_cli_token() -> Option<String> {
    let mut command = Command::new("gh");
    command.args(["auth", "token", "--hostname", "github.com"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    let token = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && !token.is_empty()).then_some(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_401_means_a_dead_token() {
        assert!(Error::from(ureq::Error::StatusCode(401)).is_rejected());
        assert!(!Error::from(ureq::Error::StatusCode(503)).is_rejected());
        assert!(!Error::from(ureq::Error::HostNotFound).is_rejected());
    }

    #[test]
    fn device_code_answer() {
        let body = r#"{"device_code":"dc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#;
        let code = parse_device_code(body).unwrap();
        assert_eq!(code.user_code, "WDJB-MJHT");
        assert_eq!(code.interval, 5);

        let err = parse_device_code(
            r#"{"error":"unauthorized_client","error_description":"Device flow is disabled"}"#,
        )
        .unwrap_err();
        assert_eq!(err.0, "Device flow is disabled");
    }

    #[test]
    fn poll_answers() {
        assert_eq!(
            parse_poll(r#"{"error":"authorization_pending"}"#),
            Poll::Pending
        );
        assert_eq!(
            parse_poll(r#"{"error":"slow_down","interval":10}"#),
            Poll::SlowDown
        );
        assert_eq!(parse_poll(r#"{"error":"access_denied"}"#), Poll::Denied);
        assert_eq!(parse_poll(r#"{"error":"expired_token"}"#), Poll::Expired);
        assert_eq!(
            parse_poll(r#"{"access_token":"gho_x","token_type":"bearer","scope":"repo"}"#),
            Poll::Token("gho_x".into())
        );
        assert!(matches!(parse_poll("nope"), Poll::Failed(_)));
    }

    #[test]
    fn user_json() {
        let user: User = serde_json::from_str(
            r#"{"login":"octocat","name":null,"avatar_url":"https://a/u/1?v=4","html_url":"https://github.com/octocat","id":1}"#,
        )
        .unwrap();
        assert_eq!(user.login, "octocat");
        assert_eq!(user.name, None);
    }
}

#[cfg(test)]
mod live {
    /// Needs network and a signed-in `gh`: `cargo test -p reicod-github -- --ignored`
    #[test]
    #[ignore]
    fn signs_in_with_gh_cli() {
        let token = super::gh_cli_token().expect("gh is not signed in");
        let user = super::user(&token).unwrap();
        assert!(!user.login.is_empty());
        let avatar = super::avatar(&user).unwrap();
        assert!(avatar.len() > 100);
    }

    /// Publishes a note the way the app does, reads it back, updates it, deletes it.
    #[test]
    #[ignore]
    fn publishes_a_note() {
        use crate::gist;
        let token = super::gh_cli_token().expect("gh is not signed in");
        let scopes = gist::scopes(&token).unwrap();
        assert!(gist::can_write_gists(&scopes), "{scopes:?}");

        let description = gist::note_description("ReiCod live test");
        let files = [(
            "Live test.md".to_owned(),
            "# Live test\n\nSee [[Other]].\n".to_owned(),
        )];
        let created = gist::create_gist(&token, &description, false, &files).unwrap();
        let result = std::panic::catch_unwind(|| {
            assert!(!created.public);
            let read = gist::get_gist(&token, &created.id).unwrap();
            assert_eq!(
                read.description.as_deref(),
                Some("ReiCod live test #reicod")
            );
            assert!(read.text("Live test.md").unwrap().contains("[[Other]]"));
            // a rename: new file in, old file out
            gist::update_gist(
                &token,
                &created.id,
                &description,
                &[
                    ("Live test.md".into(), None),
                    ("Renamed.md".into(), Some("# Renamed\n".into())),
                ],
            )
            .unwrap();
            let read = gist::get_gist(&token, &created.id).unwrap();
            assert_eq!(read.files.keys().collect::<Vec<_>>(), ["Renamed.md"]);
            assert!(gist::list_gists(&token)
                .unwrap()
                .iter()
                .any(|g| g.id == created.id));
        });
        gist::delete_gist(&token, &created.id).unwrap();
        let gone = gist::get_gist(&token, &created.id).unwrap_err();
        assert!(gone.0.contains("404"), "{}", gone.0);
        result.unwrap();
    }

    /// A secret gist like the settings one, made and removed.
    #[test]
    #[ignore]
    fn secret_gist() {
        use crate::gist;
        let token = super::gh_cli_token().expect("gh is not signed in");
        let created = gist::create_gist(
            &token,
            "ReiCod live test (secret)",
            false,
            &[("settings.toml".into(), "[ui]\nlanguage = \"ru\"\n".into())],
        )
        .unwrap();
        let read = gist::get_gist(&token, &created.id);
        gist::delete_gist(&token, &created.id).unwrap();
        let read = read.unwrap();
        assert!(!read.public);
        assert!(crate::sync::parse_time(&read.updated_at).unwrap() > 1_700_000_000);
        assert_eq!(
            read.text("settings.toml"),
            Some("[ui]\nlanguage = \"ru\"\n")
        );
    }
}
