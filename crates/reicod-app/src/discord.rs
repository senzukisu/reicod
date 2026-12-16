//! Discord Rich Presence: what ReiCod shows on your Discord profile. The
//! templates come from `[discord]`; whatever is left out there falls back to
//! `default_text`, in the interface language.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{App, Global};
use reicod_discord::{render, Activity, Button, Presence, Vars};
use reicod_settings::{DiscordSettings, Elapsed};

use crate::i18n::t;

/// ReiCod's own Discord application. Its Application ID is public.
pub const APP_ID: &str = "911266034638528602";

pub const WEBSITE: &str = "https://senzukisu.github.io/reicod/";
const ICON: &str = "https://senzukisu.github.io/reicod/assets/icon-256.png";

/// The text fields of `[discord]`, in the order the settings page shows them.
pub const FIELDS: &[&str] = &[
    "details",
    "state",
    "idle_details",
    "idle_state",
    "large_image",
    "large_text",
    "small_image",
    "small_text",
    "button1_label",
    "button1_url",
    "button2_label",
    "button2_url",
    "client_id",
];

/// What a field holds when the settings don't say.
pub fn default_text(field: &str) -> &'static str {
    match field {
        "details" => t("Редактирует {file}", "Editing {file}"),
        "state" => t("Проект {project}[ · {branch}]", "In {project}[ · {branch}]"),
        "idle_details" => t("Ничего не открыто", "Idling"),
        "idle_state" => t("[Проект {project}]", "[In {project}]"),
        "large_image" => ICON,
        "large_text" => "{app} {version}",
        "small_image" | "small_text" => "",
        "button1_label" => "ReiCod",
        "button1_url" => WEBSITE,
        "button2_label" | "button2_url" | "client_id" => "",
        _ => "",
    }
}

/// The field as set, or its default.
pub fn field(s: &DiscordSettings, name: &str) -> String {
    let set = match name {
        "details" => &s.details,
        "state" => &s.state,
        "idle_details" => &s.idle_details,
        "idle_state" => &s.idle_state,
        "large_image" => &s.large_image,
        "large_text" => &s.large_text,
        "small_image" => &s.small_image,
        "small_text" => &s.small_text,
        "button1_label" => &s.button1_label,
        "button1_url" => &s.button1_url,
        "button2_label" => &s.button2_label,
        "button2_url" => &s.button2_url,
        "client_id" => &s.client_id,
        _ => &None,
    };
    set.clone().unwrap_or_else(|| default_text(name).to_owned())
}

pub fn enabled(s: &DiscordSettings) -> bool {
    s.enabled.unwrap_or(true)
}

/// The app ID in use: yours if set, else ReiCod's.
pub fn client_id(s: &DiscordSettings) -> String {
    let own = field(s, "client_id");
    if own.trim().is_empty() {
        APP_ID.to_owned()
    } else {
        own.trim().to_owned()
    }
}

/// What the workspace knows right now.
#[derive(Default, Clone)]
pub struct Info {
    pub root: Option<PathBuf>,
    pub file: Option<PathBuf>,
    pub language: Option<String>,
    /// 1-based.
    pub line: usize,
    pub column: usize,
    pub lines: usize,
}

struct State {
    presence: Option<Presence>,
    started: i64,
    /// The file on screen and since when.
    file: Option<(PathBuf, i64)>,
    branch: Option<(PathBuf, Instant, String)>,
    vars: Vars,
    on_file: bool,
}

impl Global for State {}

pub fn init(cx: &mut App) {
    cx.set_global(State {
        presence: None,
        started: now(),
        file: None,
        branch: None,
        vars: sample_vars(),
        on_file: true,
    });
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Variables for the settings preview before anything is open.
fn sample_vars() -> Vars {
    Vars::from([
        ("file", "main.rs".to_owned()),
        ("path", "src/main.rs".to_owned()),
        ("extension", "rs".to_owned()),
        ("language", "Rust".to_owned()),
        ("project", "reicod".to_owned()),
        ("branch", "main".to_owned()),
        ("line", "42".to_owned()),
        ("column", "8".to_owned()),
        ("lines", "310".to_owned()),
        ("app", "ReiCod".to_owned()),
        ("version", env!("CARGO_PKG_VERSION").to_owned()),
    ])
}

/// Called on every workspace render; only changes reach Discord.
pub fn update(info: Info, cx: &mut App) {
    let settings = crate::settings::get(cx).discord.clone();
    let state = cx.global_mut::<State>();
    let vars = vars(&info, state);
    state.on_file = info.file.is_some();
    state.vars = vars.clone();

    let id = client_id(&settings);
    if !enabled(&settings) || id.is_empty() {
        // dropping the handle clears the presence
        state.presence = None;
        return;
    }
    let activity = activity(&settings, &vars, info.file.is_some(), state);
    state
        .presence
        .get_or_insert_with(Presence::new)
        .set(&id, Some(activity));
}

fn vars(info: &Info, state: &mut State) -> Vars {
    let mut vars = Vars::new();
    let project = info
        .root
        .as_deref()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let file = info.file.as_deref();
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let relative = file.map(|f| {
        info.root
            .as_deref()
            .and_then(|r| f.strip_prefix(r).ok())
            .unwrap_or(f)
            .display()
            .to_string()
            .replace('\\', "/")
    });

    // the file timer restarts when another file comes up
    match (file, &state.file) {
        (Some(f), Some((old, _))) if old == f => {}
        (Some(f), _) => state.file = Some((f.to_path_buf(), now())),
        (None, _) => state.file = None,
    }

    vars.insert("file", file.and_then(name).unwrap_or_default());
    vars.insert("path", relative.unwrap_or_default());
    vars.insert(
        "extension",
        file.and_then(Path::extension)
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    vars.insert("language", info.language.clone().unwrap_or_default());
    vars.insert("project", project);
    vars.insert("branch", branch(info.root.as_deref(), state));
    let number = |n: usize, on: bool| if on { n.to_string() } else { String::new() };
    vars.insert("line", number(info.line, file.is_some()));
    vars.insert("column", number(info.column, file.is_some()));
    vars.insert("lines", number(info.lines, file.is_some()));
    vars.insert("app", "ReiCod".to_owned());
    vars.insert("version", env!("CARGO_PKG_VERSION").to_owned());
    vars
}

/// Reads `.git/HEAD` at most every few seconds.
fn branch(root: Option<&Path>, state: &mut State) -> String {
    let Some(root) = root else {
        return String::new();
    };
    if let Some((cached, at, name)) = &state.branch {
        if cached == root && at.elapsed() < Duration::from_secs(5) {
            return name.clone();
        }
    }
    let name = reicod_workspace::git::current_branch(root).unwrap_or_default();
    state.branch = Some((root.to_path_buf(), Instant::now(), name.clone()));
    name
}

fn activity(s: &DiscordSettings, vars: &Vars, on_file: bool, state: &State) -> Activity {
    let text = |name: &str| render(&field(s, name), vars);
    let (details, line2) = if on_file {
        ("details", "state")
    } else {
        ("idle_details", "idle_state")
    };
    let start = match s.elapsed.unwrap_or_default() {
        Elapsed::App => Some(state.started),
        Elapsed::File => state.file.as_ref().map(|(_, t)| *t).or(Some(state.started)),
        Elapsed::Off => None,
    };
    Activity {
        details: text(details),
        state: text(line2),
        large_image: text("large_image"),
        large_text: text("large_text"),
        small_image: text("small_image"),
        small_text: text("small_text"),
        start,
        buttons: [
            ("button1_label", "button1_url"),
            ("button2_label", "button2_url"),
        ]
        .into_iter()
        .map(|(label, url)| Button {
            label: text(label),
            url: text(url),
        })
        .collect(),
    }
}

/// The two lines as Discord would show them now, for the settings preview.
pub fn preview(cx: &App) -> (String, String, String) {
    let settings = &crate::settings::get(cx).discord;
    let state = cx.global::<State>();
    let a = activity(settings, &state.vars, state.on_file, state);
    (a.details, a.state, a.large_text)
}
