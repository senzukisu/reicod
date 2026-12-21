//! The signed-in GitHub account: avatar in the title bar, token in the OS keychain.

use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AppContext, Context, Entity, Global, Image, ImageFormat, Task, TaskExt as _};
use reicod_github::{self as github, DeviceCode, Poll, User};

use crate::i18n::t;
use crate::settings;

/// Key of the token in the Windows Credential Manager / macOS keychain.
const CREDENTIALS_URL: &str = "https://github.com/reicod";

/// OAuth app of ReiCod with the device flow turned on. Can be overridden
/// with `[github] client_id` in settings.toml.
pub const CLIENT_ID: Option<&str> = Some("Ov23liLfsNKeAuyGf4Lr");

pub enum State {
    SignedOut,
    /// Waiting for the user to enter `code` on GitHub.
    Waiting(DeviceCode),
    Loading,
    SignedIn {
        user: User,
        avatar: Option<Arc<Image>>,
        /// For sync and publishing; never shown.
        token: String,
        /// The token may write gists. Signed in before gists were asked for: no.
        gists: bool,
    },
}

pub struct Account {
    pub state: State,
    pub error: Option<String>,
    _task: Option<Task<()>>,
}

struct GlobalAccount(Entity<Account>);
impl Global for GlobalAccount {}

pub fn init(cx: &mut App) {
    let account = cx.new(|cx| {
        let mut this = Account {
            state: State::Loading,
            error: None,
            _task: None,
        };
        this.restore(cx);
        this
    });
    cx.set_global(GlobalAccount(account));
}

pub fn account(cx: &App) -> Entity<Account> {
    cx.global::<GlobalAccount>().0.clone()
}

impl Account {
    /// Token, login and whether gists are allowed, when signed in.
    pub fn session(&self) -> Option<(String, String, bool)> {
        match &self.state {
            State::SignedIn {
                user, token, gists, ..
            } => Some((token.clone(), user.login.clone(), *gists)),
            _ => None,
        }
    }

    pub fn avatar(&self) -> Option<Arc<Image>> {
        match &self.state {
            State::SignedIn { avatar, .. } => avatar.clone(),
            _ => None,
        }
    }

    /// Picks up a token saved by an earlier session.
    fn restore(&mut self, cx: &mut Context<Self>) {
        let read = cx.read_credentials(CREDENTIALS_URL);
        self._task = Some(cx.spawn(async move |this, cx| {
            let token = match read.await {
                Ok(Some((_, token))) => String::from_utf8(token).ok(),
                _ => None,
            };
            let _ = this.update(cx, |this, cx| match token {
                Some(token) => this.load_user(token, false, cx),
                None => {
                    this.state = State::SignedOut;
                    cx.notify();
                }
            });
        }));
    }

    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, State::Waiting(_) | State::SignedIn { .. }) {
            return;
        }
        self.error = None;
        self.state = State::Loading;
        cx.notify();

        let client_id = settings::get(cx)
            .github
            .client_id
            .clone()
            .or(CLIENT_ID.map(str::to_owned));
        let Some(client_id) = client_id else {
            // no OAuth app: reuse the GitHub CLI login if there is one
            let task = cx.background_spawn(async { github::gh_cli_token() });
            self._task = Some(cx.spawn(async move |this, cx| {
                let token = task.await;
                let _ = this.update(cx, |this, cx| match token {
                    Some(token) => this.load_user(token, true, cx),
                    None => this.fail(
                        t(
                            "Войти не получилось: установите GitHub CLI и выполните `gh auth login`, \
                             или укажите [github] client_id в settings.toml.",
                            "Couldn't sign in: install the GitHub CLI and run `gh auth login`, \
                             or set [github] client_id in settings.toml.",
                        )
                        .into(),
                        cx,
                    ),
                });
            }));
            return;
        };

        let request = {
            let client_id = client_id.clone();
            cx.background_spawn(async move { github::request_device_code(&client_id) })
        };
        self._task = Some(cx.spawn(async move |this, cx| {
            let code = match request.await {
                Ok(code) => code,
                Err(err) => {
                    let _ = this.update(cx, |this, cx| this.fail(err.0, cx));
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.user_code.clone()));
                cx.open_url(&code.verification_uri);
                this.state = State::Waiting(code.clone());
                cx.notify();
            });

            let mut interval = code.interval.max(5);
            let deadline = std::time::Instant::now() + Duration::from_secs(code.expires_in);
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(interval))
                    .await;
                // signed out or cancelled meanwhile
                let waiting = this
                    .read_with(cx, |this, _| matches!(this.state, State::Waiting(_)))
                    .unwrap_or(false);
                if !waiting {
                    return;
                }
                let poll = {
                    let client_id = client_id.clone();
                    let device_code = code.device_code.clone();
                    cx.background_spawn(async move { github::poll_token(&client_id, &device_code) })
                        .await
                };
                let outcome = match poll {
                    Poll::Pending if std::time::Instant::now() < deadline => continue,
                    Poll::SlowDown => {
                        interval += 5;
                        continue;
                    }
                    Poll::Token(token) => Ok(token),
                    Poll::Pending | Poll::Expired => Err(t(
                        "Код устарел, попробуйте ещё раз.",
                        "The code expired, try again.",
                    )
                    .to_owned()),
                    Poll::Denied => Err(t("Вход отменён.", "Sign-in was cancelled.").to_owned()),
                    Poll::Failed(err) => Err(err),
                };
                let _ = this.update(cx, |this, cx| match outcome {
                    Ok(token) => this.load_user(token, true, cx),
                    Err(err) => this.fail(err, cx),
                });
                return;
            }
        }));
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, State::Waiting(_)) {
            self.state = State::SignedOut;
            self._task = None;
            cx.notify();
        }
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        self.state = State::SignedOut;
        self.error = None;
        self._task = None;
        cx.delete_credentials(CREDENTIALS_URL).detach();
        cx.notify();
    }

    fn fail(&mut self, error: String, cx: &mut Context<Self>) {
        log::warn!("GitHub sign-in: {error}");
        self.state = State::SignedOut;
        self.error = Some(error);
        cx.notify();
    }

    fn load_user(&mut self, token: String, save: bool, cx: &mut Context<Self>) {
        self.state = State::Loading;
        cx.notify();
        let fetch = {
            let token = token.clone();
            cx.background_spawn(async move {
                let user = github::user(&token)?;
                let gists = github::gist::scopes(&token)
                    .map(|s| github::gist::can_write_gists(&s))
                    .unwrap_or(true);
                let avatar = match github::avatar(&user) {
                    Ok(bytes) => {
                        save_avatar(&user.login, &bytes);
                        Some(bytes)
                    }
                    Err(err) => {
                        log::warn!("GitHub avatar: {}", err.0);
                        cached_avatar(&user.login)
                    }
                };
                Ok::<_, github::Error>((user, avatar, gists))
            })
        };
        self._task = Some(cx.spawn(async move |this, cx| {
            let result = fetch.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok((user, avatar, gists)) => {
                    if save {
                        cx.write_credentials(CREDENTIALS_URL, &user.login, token.as_bytes())
                            .detach_and_log_err(cx);
                    }
                    let avatar = avatar
                        .map(|bytes| Arc::new(Image::from_bytes(image_format(&bytes), bytes)));
                    this.state = State::SignedIn {
                        user,
                        avatar,
                        token: token.clone(),
                        gists,
                    };
                    this.error = None;
                    cx.notify();
                }
                Err(err) => {
                    // forget a saved token only when GitHub refused it: without
                    // a network it's still good for the next start
                    if !save && err.is_rejected() {
                        cx.delete_credentials(CREDENTIALS_URL).detach();
                    }
                    this.fail(err.0, cx);
                }
            });
        }));
    }
}

/// The last avatar that downloaded, for when the avatar host can't be reached.
fn avatar_path(login: &str) -> Option<std::path::PathBuf> {
    let login: String = login
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    Some(reicod_settings::config_dir()?.join(format!("avatar-{login}")))
}

fn save_avatar(login: &str, bytes: &[u8]) {
    if let Some(path) = avatar_path(login) {
        let _ = std::fs::write(path, bytes);
    }
}

fn cached_avatar(login: &str) -> Option<Vec<u8>> {
    std::fs::read(avatar_path(login)?)
        .ok()
        .filter(|b| !b.is_empty())
}

fn image_format(bytes: &[u8]) -> ImageFormat {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [b'G', b'I', b'F', ..] => ImageFormat::Gif,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageFormat::Webp,
        _ => ImageFormat::Jpeg,
    }
}
