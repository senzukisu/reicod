//! Loads `settings.toml` and applies it: theme, fonts, languages.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{App, Global};
use reicod_settings::{Settings, SettingsFile, ThemeMode, DEFAULT_FILE};
use reicod_syntax::LanguageRegistry;
use reicod_ui::Theme;

use crate::languages::Languages;

pub struct SettingsStore {
    pub settings: Settings,
    path: Option<PathBuf>,
    /// Text of the file as last read, to skip reloads when nothing changed.
    text: Option<String>,
    /// Problems with settings.toml or user languages, shown in the status bar.
    pub errors: Vec<String>,
}

impl Global for SettingsStore {}

pub fn init(cx: &mut App) {
    cx.set_global(SettingsStore {
        settings: Settings::default(),
        path: reicod_settings::settings_path(),
        text: None,
        errors: Vec::new(),
    });
    reload(cx);
    if cx.global::<SettingsStore>().text.is_none() {
        apply(cx);
    }
}

pub fn get(cx: &App) -> &Settings {
    &cx.global::<SettingsStore>().settings
}

pub fn errors(cx: &App) -> &[String] {
    &cx.global::<SettingsStore>().errors
}

pub fn path(cx: &App) -> Option<PathBuf> {
    cx.global::<SettingsStore>().path.clone()
}

pub fn is_settings_file(path: &Path, cx: &App) -> bool {
    cx.global::<SettingsStore>().path.as_deref() == Some(path)
}

/// Re-reads the file if it changed. A broken file keeps the previous settings.
pub fn reload(cx: &mut App) {
    let store = cx.global::<SettingsStore>();
    let Some(path) = store.path.clone() else {
        return;
    };
    let text = std::fs::read_to_string(&path).ok();
    if text == store.text {
        return;
    }

    let store = cx.global_mut::<SettingsStore>();
    store.text = text.clone();
    match Settings::parse(text.as_deref().unwrap_or_default()) {
        Ok(settings) => store.settings = settings,
        Err(err) => {
            store.errors = vec![format!("settings.toml: {err}")];
            cx.refresh_windows();
            return;
        }
    }
    apply(cx);
    // changed here or by hand: the account gets it too
    if text.is_some() {
        crate::sync::sync_settings(cx);
    }
}

/// Changes the file from the UI, keeping the user's comments.
pub fn update(cx: &mut App, f: impl FnOnce(&mut SettingsFile)) {
    let Some(path) = path(cx) else { return };
    let text = ensure_file(&path).unwrap_or_else(|_| DEFAULT_FILE.to_owned());
    let mut file = match SettingsFile::parse(&text) {
        Ok(file) => file,
        Err(err) => {
            cx.global_mut::<SettingsStore>().errors = vec![format!("settings.toml: {err}")];
            cx.refresh_windows();
            return;
        }
    };
    f(&mut file);
    if let Err(err) = std::fs::write(&path, file.to_string()) {
        cx.global_mut::<SettingsStore>().errors = vec![format!("{}: {err}", path.display())];
        cx.refresh_windows();
        return;
    }
    reload(cx);
}

/// Creates settings.toml with the commented template if it doesn't exist yet.
pub fn ensure_file(path: &Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, DEFAULT_FILE)?;
            Ok(DEFAULT_FILE.to_owned())
        }
        Err(err) => Err(err),
    }
}

/// "Open with ReiCod" in Explorer speaks the interface language, not the one the
/// installer ran in. Checked once at startup and again when the language changes.
fn relabel_explorer_menu(lang: crate::i18n::Lang, cx: &mut App) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static LABELED: AtomicU8 = AtomicU8::new(u8::MAX);
    if !cfg!(windows) || LABELED.swap(lang as u8, Ordering::Relaxed) == lang as u8 {
        return;
    }
    let label = reicod_explorer::label(lang.code());
    gpui::AppContext::background_spawn(cx, async move {
        if let Err(err) = reicod_explorer::relabel(label) {
            log::warn!("explorer menu: {err}");
        }
    })
    .detach();
}

fn apply(cx: &mut App) {
    let settings = get(cx).clone();
    let lang = crate::i18n::Lang::from_setting(settings.ui.language.as_deref());
    crate::i18n::set(lang);
    relabel_explorer_menu(lang, cx);

    let mut theme = match settings.theme {
        ThemeMode::Dark => Theme::dark(),
        ThemeMode::Light => Theme::light(),
    };
    if let Some(family) = &settings.ui.font_family {
        theme.ui_font_family = family.clone().into();
    }
    if let Some(family) = &settings.editor.font_family {
        theme.buffer_font_family = family.clone().into();
    }
    theme.ui_font_size = settings.ui.font_size;
    theme.buffer_font_size = settings.editor.font_size;
    theme.buffer_line_height = settings.editor.line_height;
    cx.set_global(theme);
    crate::keymap::set_preset(
        crate::keymap::Preset::from_setting(settings.ui.keymap.as_deref()),
        cx,
    );

    let mut registry = LanguageRegistry::builtin();
    let mut errors = Vec::new();
    if let Some(dir) = reicod_settings::extensions_dir() {
        errors.extend(registry.load_dir(&dir).into_iter().map(|e| e.to_string()));
    }
    for (name, language) in &settings.languages {
        registry.configure(name, language.enabled, &language.path_suffixes);
    }
    cx.set_global(Languages(Arc::new(registry)));

    cx.global_mut::<SettingsStore>().errors = errors;
    cx.refresh_windows();
}
