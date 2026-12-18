//! Everything that goes through the GitHub account: settings in a secret
//! gist, published notes as secret gists the website opens by link, and the notes
//! folder in a private repository. The network work runs in the background.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Global, Task};
use reicod_github::gist::{self, Gist};
use reicod_github::sync::{self as plan, Step, SyncState};
use reicod_workspace::notes_sync::{self, Auth, Outcome};

use crate::i18n::t;

const SETTINGS_FILE: &str = "settings.toml";
/// Returning to the window re-checks the settings at most this often.
const SETTINGS_RECHECK: Duration = Duration::from_secs(300);

#[derive(Default)]
struct Sync {
    settings_running: bool,
    /// Changed again while a sync ran: one more round after it.
    settings_again: bool,
    settings_checked: Option<Instant>,
    /// Who the settings were last synced for, to start again after a new sign-in.
    synced_login: Option<String>,
    /// The last outcome, for the settings window.
    pub settings_status: Option<String>,
}

impl Global for Sync {}

pub fn init(cx: &mut App) {
    cx.set_global(Sync::default());
    let account = crate::account::account(cx);
    cx.observe(&account, |account, cx| {
        let login = account.read(cx).session().map(|(_, login, _)| login);
        if login.is_some() && login != cx.global::<Sync>().synced_login {
            cx.global_mut::<Sync>().synced_login = login;
            sync_settings(cx);
        }
    })
    .detach();
}

fn sync_dir() -> Option<PathBuf> {
    let dir = reicod_settings::config_dir()?.join("sync");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub fn settings_status(cx: &App) -> Option<String> {
    cx.global::<Sync>().settings_status.clone()
}

/// When the window comes back: the settings may have changed on another computer.
pub fn window_activated(cx: &mut App) {
    let due = cx
        .global::<Sync>()
        .settings_checked
        .is_none_or(|at| at.elapsed() > SETTINGS_RECHECK);
    if due {
        sync_settings(cx);
    }
}

/// Brings settings.toml and its gist together, whichever way is newer.
pub fn sync_settings(cx: &mut App) {
    // settings load before the account and this module exist
    if !cx.has_global::<Sync>() || !crate::settings::get(cx).sync.settings {
        return;
    }
    if cx.global::<Sync>().settings_running {
        cx.global_mut::<Sync>().settings_again = true;
        return;
    }
    let Some((token, _, gists)) = crate::account::account(cx).read(cx).session() else {
        return;
    };
    if !gists {
        cx.global_mut::<Sync>().settings_status = Some(regrant().into());
        return;
    }
    let (Some(path), Some(dir)) = (crate::settings::path(cx), sync_dir()) else {
        return;
    };
    let sync = cx.global_mut::<Sync>();
    sync.settings_running = true;
    sync.settings_checked = Some(Instant::now());
    sync.settings_status = Some(t("Синхронизируем…", "Syncing…").into());
    cx.refresh_windows();
    let job =
        cx.background_spawn(async move { settings_job(&token, &path, &dir.join("settings.json")) });
    cx.spawn(async move |cx| {
        let result = job.await;
        cx.update(|cx| {
            let status = match result {
                Ok(Step::Download) => {
                    crate::settings::reload(cx);
                    t(
                        "Настройки получены из аккаунта",
                        "Settings came from your account",
                    )
                }
                Ok(Step::Upload | Step::Create) => t(
                    "Настройки сохранены в аккаунте",
                    "Settings saved to your account",
                ),
                Ok(Step::Nothing) => t(
                    "Настройки совпадают с аккаунтом",
                    "Settings match your account",
                ),
                Err(err) => {
                    log::warn!("settings sync: {err}");
                    let sync = cx.global_mut::<Sync>();
                    sync.settings_running = false;
                    sync.settings_status = Some(crate::tr!(
                        "Не получилось синхронизировать: {err}",
                        "Couldn't sync: {err}",
                        "Не вдалося синхронізувати: {err}"
                    ));
                    cx.refresh_windows();
                    return;
                }
            };
            let sync = cx.global_mut::<Sync>();
            sync.settings_running = false;
            sync.settings_status = Some(status.into());
            if std::mem::take(&mut sync.settings_again) {
                sync_settings(cx);
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

fn regrant() -> &'static str {
    t(
        "Нужно разрешение на gist: выйдите из GitHub и войдите снова.",
        "Gists need permission: sign out of GitHub and sign in again.",
    )
}

fn is_missing(err: &reicod_github::Error) -> bool {
    err.0.contains("404")
}

fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

fn settings_job(token: &str, path: &Path, state_path: &Path) -> Result<Step, String> {
    let err = |e: reicod_github::Error| e.0;
    let mut state: SyncState = read_json(state_path);
    let local = std::fs::read_to_string(path).unwrap_or_default();
    let local_time = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);

    let mut remote: Option<Gist> = None;
    if let Some(id) = state.gist_id.clone() {
        match gist::get_gist(token, &id) {
            Ok(g) => remote = Some(g),
            Err(e) if is_missing(&e) => state = SyncState::default(),
            Err(e) => return Err(e.0),
        }
    }
    if remote.is_none() {
        let found = gist::list_gists(token)
            .map_err(err)?
            .into_iter()
            .find(|g| !g.public && g.description.as_deref() == Some(gist::SETTINGS_DESCRIPTION));
        if let Some(found) = found {
            remote = Some(gist::get_gist(token, &found.id).map_err(err)?);
        }
    }

    let remote_text = remote
        .as_ref()
        .and_then(|g| g.text(SETTINGS_FILE))
        .map(str::to_owned);
    let remote_time = remote.as_ref().map(|g| g.updated_at.clone());
    let local_newer = remote_time
        .as_deref()
        .and_then(plan::parse_time)
        .is_some_and(|remote| local_time > remote);
    let mut step = plan::decide(
        &state,
        plan::hash(&local),
        remote_time.as_deref(),
        local_newer,
    );
    if step == Step::Download && remote_text.is_none() {
        step = Step::Upload;
    }
    // a gist can't hold an empty file
    let upload_text = if local.trim().is_empty() {
        "# ReiCod settings\n".to_owned()
    } else {
        local.clone()
    };

    match step {
        Step::Create => {
            if local.trim().is_empty() {
                return Ok(Step::Nothing);
            }
            let created = gist::create_gist(
                token,
                gist::SETTINGS_DESCRIPTION,
                false,
                &[(SETTINGS_FILE.into(), upload_text)],
            )
            .map_err(err)?;
            state = SyncState {
                gist_id: Some(created.id),
                remote_updated_at: Some(created.updated_at),
                local_hash: Some(plan::hash(&local)),
            };
        }
        Step::Upload => {
            let id = remote.as_ref().map(|g| g.id.clone()).unwrap_or_default();
            let updated = gist::update_gist(
                token,
                &id,
                gist::SETTINGS_DESCRIPTION,
                &[(SETTINGS_FILE.into(), Some(upload_text))],
            )
            .map_err(err)?;
            state = SyncState {
                gist_id: Some(updated.id),
                remote_updated_at: Some(updated.updated_at),
                local_hash: Some(plan::hash(&local)),
            };
        }
        Step::Download => {
            let text = remote_text.unwrap_or_default();
            // what this computer had is kept next to it
            if !local.trim().is_empty() && plan::hash(&local) != plan::hash(&text) {
                let _ = std::fs::write(path.with_extension("toml.bak"), &local);
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(path, &text).map_err(|e| e.to_string())?;
            let g = remote.expect("downloaded from a gist");
            state = SyncState {
                gist_id: Some(g.id),
                remote_updated_at: Some(g.updated_at),
                local_hash: Some(plan::hash(&text)),
            };
        }
        Step::Nothing => {
            if state.gist_id.is_none() {
                state.gist_id = remote.map(|g| g.id);
            }
        }
    }
    write_json(state_path, &state)?;
    Ok(step)
}

/// The note's title: its first `# Heading`, or else the file name.
pub fn note_title(path: &Path, text: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix("# "))
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

fn published_path() -> Option<PathBuf> {
    Some(sync_dir()?.join("published.json"))
}

fn published_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Publishes (or updates) a note on the website. Resolves to its address.
pub fn publish_note(path: PathBuf, text: String, cx: &mut App) -> Task<Result<String, String>> {
    let Some((token, _, gists)) = crate::account::account(cx).read(cx).session() else {
        return Task::ready(Err(sign_in_first().into()));
    };
    if !gists {
        return Task::ready(Err(regrant().into()));
    }
    if text.trim().is_empty() {
        return Task::ready(Err(t(
            "Пустую заметку не опубликовать",
            "An empty note can't be published",
        )
        .into()));
    }
    let Some(map_path) = published_path() else {
        return Task::ready(Err("no config folder".into()));
    };
    cx.background_spawn(async move {
        let mut map: BTreeMap<String, String> = read_json(&map_path);
        let key = published_key(&path);
        let name = gist::gist_file_name(&path);
        let description = gist::note_description(&note_title(&path, &text));
        let mut public_copy = None;
        if let Some(id) = map.get(&key).cloned() {
            match gist::get_gist(&token, &id) {
                // published by 0.4.1 or earlier as a public gist, which GitHub can't
                // make secret: a secret copy takes its place below
                Ok(existing) if existing.public => public_copy = Some(id),
                Ok(existing) => {
                    // a renamed note: drop the old file
                    let mut files: Vec<(String, Option<String>)> = existing
                        .files
                        .keys()
                        .filter(|n| **n != name)
                        .map(|n| (n.clone(), None))
                        .collect();
                    files.push((name, Some(text)));
                    gist::update_gist(&token, &id, &description, &files).map_err(|e| e.0)?;
                    return Ok(gist::note_url(&id));
                }
                Err(e) if is_missing(&e) => {}
                Err(e) => return Err(e.0),
            }
        }
        let created =
            gist::create_gist(&token, &description, false, &[(name, text)]).map_err(|e| e.0)?;
        map.insert(key, created.id.clone());
        write_json(&map_path, &map)?;
        if let Some(old) = public_copy {
            if let Err(err) = gist::delete_gist(&token, &old) {
                log::warn!("couldn't delete the public copy {old}: {}", err.0);
            }
        }
        Ok(gist::note_url(&created.id))
    })
}

/// Takes a note off the website.
pub fn unpublish_note(path: PathBuf, cx: &mut App) -> Task<Result<(), String>> {
    let Some((token, _, _)) = crate::account::account(cx).read(cx).session() else {
        return Task::ready(Err(sign_in_first().into()));
    };
    let Some(map_path) = published_path() else {
        return Task::ready(Err("no config folder".into()));
    };
    cx.background_spawn(async move {
        let mut map: BTreeMap<String, String> = read_json(&map_path);
        let Some(id) = map.remove(&published_key(&path)) else {
            return Err(t("Эта заметка не опубликована", "This note isn't published").into());
        };
        match gist::delete_gist(&token, &id) {
            Ok(()) => {}
            Err(e) if is_missing(&e) => {}
            Err(e) => return Err(e.0),
        }
        write_json(&map_path, &map)
    })
}

fn sign_in_first() -> &'static str {
    t("Сначала войдите через GitHub", "Sign in with GitHub first")
}

/// `[sync] notes_folder`, or `Documents/ReiCod Notes`.
pub fn notes_folder(cx: &App) -> Option<PathBuf> {
    if let Some(folder) = crate::settings::get(cx)
        .sync
        .notes_folder
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
    {
        return Some(PathBuf::from(folder));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join("Documents").join("ReiCod Notes"))
}

pub fn is_in_notes_folder(path: &Path, cx: &App) -> bool {
    notes_folder(cx).is_some_and(|folder| {
        let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
        let (path, folder) = (norm(path), norm(&folder));
        path == folder || path.starts_with(&format!("{}/", folder.trim_end_matches('/')))
    })
}

/// One round of the notes folder with the `reicod-notes` repository.
pub fn sync_notes(cx: &mut App) -> Task<Result<Outcome, String>> {
    let Some((token, login, _)) = crate::account::account(cx).read(cx).session() else {
        return Task::ready(Err(sign_in_first().into()));
    };
    let Some(folder) = notes_folder(cx) else {
        return Task::ready(Err("no notes folder".into()));
    };
    cx.background_spawn(async move {
        let url = gist::ensure_notes_repo(&token, &login).map_err(|e| e.0)?;
        let auth = Auth {
            email: format!("{login}@users.noreply.github.com"),
            name: login,
            token: Some(token),
        };
        notes_sync::sync(&folder, &url, &auth).map_err(|e| e.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        let p = Path::new("x/Borrow checker.md");
        assert_eq!(note_title(p, "intro\n# Шпаргалка \nbody"), "Шпаргалка");
        assert_eq!(note_title(p, "## Not a title\ntext"), "Borrow checker");
        assert_eq!(note_title(p, "#tag line"), "Borrow checker");
    }

    /// Two folders as two computers, through the real `reicod-notes` repository
    /// (made private if missing). The test note is removed again at the end.
    /// `cargo test -p reicod-app live_notes -- --ignored`
    #[test]
    #[ignore]
    fn live_notes_between_two_folders() {
        let token = reicod_github::gh_cli_token().expect("gh is not signed in");
        let login = reicod_github::user(&token).unwrap().login;
        let url = gist::ensure_notes_repo(&token, &login).unwrap();
        let auth = Auth {
            email: format!("{login}@users.noreply.github.com"),
            name: login,
            token: Some(token),
        };
        let base = std::env::temp_dir().join(format!("reicod-live-notes-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        let _ = std::fs::remove_dir_all(&base);

        notes_sync::sync(&a, &url, &auth).unwrap();
        std::fs::write(a.join("Live test.md"), "# Live test\n").unwrap();
        notes_sync::sync(&a, &url, &auth).unwrap();
        notes_sync::sync(&b, &url, &auth).unwrap();
        assert!(b.join("Live test.md").is_file());

        std::fs::remove_file(b.join("Live test.md")).unwrap();
        notes_sync::sync(&b, &url, &auth).unwrap();
        notes_sync::sync(&a, &url, &auth).unwrap();
        assert!(!a.join("Live test.md").exists());
        // the token went through the environment only
        let config = std::fs::read_to_string(a.join(".git/config")).unwrap();
        assert!(!config.contains(auth.token.as_deref().unwrap()));
        assert!(!config.to_lowercase().contains("authorization"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn published_keys_ignore_slashes_and_case() {
        assert_eq!(
            published_key(Path::new(r"C:\Notes\A.md")),
            published_key(Path::new("c:/notes/a.md"))
        );
    }
}
