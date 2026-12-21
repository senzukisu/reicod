//! `settings.toml`. Missing keys fall back to defaults; edits made from the UI
//! go through `toml_edit` so the user's comments and formatting survive.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub ui: UiSettings,
    pub editor: EditorSettings,
    /// Keyed by language name, e.g. `[languages.Rust]`.
    pub languages: BTreeMap<String, LanguageSettings>,
    pub terminal: TerminalSettings,
    pub ai: AiSettings,
    pub github: GithubSettings,
    pub general: GeneralSettings,
    pub search: SearchSettings,
    pub files: FilesSettings,
    pub layout: LayoutSettings,
    pub git: GitSettings,
    pub discord: DiscordSettings,
    pub sync: SyncSettings,
}

/// `[discord]`: Rich Presence. Text left out falls back to the defaults the
/// app picks for the interface language, so "reset" is just removing keys.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordSettings {
    pub enabled: Option<bool>,
    /// Your own Discord application, for your own images.
    pub client_id: Option<String>,
    /// First line, while a file is open.
    pub details: Option<String>,
    /// Second line, while a file is open.
    pub state: Option<String>,
    /// Lines with no file open.
    pub idle_details: Option<String>,
    pub idle_state: Option<String>,
    /// An image key of the Discord app, or an https URL.
    pub large_image: Option<String>,
    pub large_text: Option<String>,
    pub small_image: Option<String>,
    pub small_text: Option<String>,
    pub elapsed: Option<Elapsed>,
    pub button1_label: Option<String>,
    pub button1_url: Option<String>,
    pub button2_label: Option<String>,
    pub button2_url: Option<String>,
}

/// What the "elapsed" timer counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Elapsed {
    /// Since ReiCod started.
    #[default]
    App,
    /// Since the current file was opened.
    File,
    Off,
}

/// `[general]`: saving and updates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub autosave: Autosave,
    /// For `autosave = "after_delay"`.
    pub autosave_delay_ms: u64,
    /// Look for a new release at startup.
    pub check_for_updates: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Autosave {
    #[default]
    Off,
    /// When the editor loses focus or the window is switched away from.
    OnFocusChange,
    /// A moment after you stop typing.
    AfterDelay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorShape {
    #[default]
    Bar,
    Block,
    Underline,
}

/// `[search]`: how Find (Ctrl+F) starts out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchSettings {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    /// Case-sensitive only when the query has a capital letter.
    pub smartcase: bool,
    /// After the last match, jump back to the first.
    pub wrap: bool,
}

/// `[files]`: the file tree and Ctrl+P.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesSettings {
    /// Show what `.gitignore` hides (target/, node_modules/ …).
    pub show_ignored: bool,
}

/// `[layout]`: what the title bar and the status bar show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutSettings {
    pub status_bar: bool,
    pub cursor_position: bool,
    pub line_endings: bool,
    pub encoding: bool,
    pub language: bool,
    pub project_button: bool,
    pub account_button: bool,
    /// Snow on the start screen around New Year.
    pub snow: bool,
}

/// `[git]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GitSettings {
    /// Branch button in the title bar.
    pub branch_button: bool,
    /// Worktree button next to it.
    pub worktree_button: bool,
    /// Marks next to lines changed since the last commit.
    pub gutter: bool,
    /// Who changed the cursor line and when, at its end.
    pub inline_blame: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            autosave: Autosave::Off,
            autosave_delay_ms: 1000,
            check_for_updates: true,
        }
    }
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            whole_word: false,
            regex: false,
            smartcase: false,
            wrap: true,
        }
    }
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            status_bar: true,
            cursor_position: true,
            line_endings: true,
            encoding: true,
            language: true,
            project_button: true,
            account_button: true,
            snow: true,
        }
    }
}

/// `[sync]`: what goes through the GitHub account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    /// settings.toml in a secret gist, the same on every computer.
    pub settings: bool,
    /// The notes folder kept in a private `reicod-notes` repository.
    /// Empty means `Documents/ReiCod Notes`.
    pub notes_folder: Option<String>,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            settings: true,
            notes_folder: None,
        }
    }
}

impl Default for GitSettings {
    fn default() -> Self {
        Self {
            branch_button: true,
            worktree_button: true,
            gutter: true,
            inline_blame: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GithubSettings {
    /// Client ID of your own GitHub OAuth app (device flow enabled).
    pub client_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// Interface language, "ru" or "en". `None` follows the system.
    pub language: Option<String>,
    /// Key preset: "vscode" (default), "jetbrains" or "sublime".
    pub keymap: Option<String>,
    /// `None` means the system UI font.
    pub font_family: Option<String>,
    pub font_size: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorSettings {
    pub font_family: Option<String>,
    pub font_size: f32,
    pub line_height: f32,
    pub tab_size: usize,
    pub line_numbers: bool,
    /// Distance from the cursor line instead of the line number.
    pub relative_line_numbers: bool,
    pub highlight_current_line: bool,
    pub cursor_shape: CursorShape,
    pub cursor_blink: bool,
    /// Let the last line scroll up to the top of the editor.
    pub scroll_beyond_last_line: bool,
    /// The whole file in miniature beside the scrollbar.
    pub minimap: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    /// Program to run; by default PowerShell on Windows, `$SHELL` elsewhere.
    pub shell: Option<String>,
    pub args: Vec<String>,
    /// Editor font when not set.
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub line_height: f32,
    /// Until a program asks for another shape.
    pub cursor_shape: TerminalCursor,
    /// Lines kept in the scrollback.
    pub scrollback: usize,
    pub working_directory: WorkingDirectory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalCursor {
    #[default]
    Block,
    Bar,
    Underline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkingDirectory {
    #[default]
    Project,
    Home,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            shell: None,
            args: Vec::new(),
            font_family: None,
            font_size: None,
            line_height: 1.3,
            cursor_shape: TerminalCursor::Block,
            scrollback: 10_000,
            working_directory: WorkingDirectory::Project,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageSettings {
    pub enabled: bool,
    /// Extra extensions or file names, added to the built-in ones.
    pub path_suffixes: Vec<String>,
    pub tab_size: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    /// Name of the agent used by default.
    pub default_agent: Option<String>,
    pub agents: Vec<AgentSettings>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentSettings {
    pub name: String,
    pub provider: Provider,
    #[serde(default)]
    pub model: Option<String>,
    /// Base URL for OpenAI-compatible servers and Ollama.
    #[serde(default)]
    pub endpoint: Option<String>,
    /// Environment variable holding the API key. Keys are never stored in the file.
    #[serde(default)]
    pub api_key_env: Option<String>,
    /// For agents started as a process (`acp`).
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Anthropic,
    Openai,
    OpenaiCompatible,
    Ollama,
    /// Agent Client Protocol: a local agent process talking JSON-RPC over stdio.
    Acp,
}

impl Provider {
    pub const ALL: [Provider; 5] = [
        Provider::Anthropic,
        Provider::Openai,
        Provider::OpenaiCompatible,
        Provider::Ollama,
        Provider::Acp,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::Openai => "openai",
            Provider::OpenaiCompatible => "openai_compatible",
            Provider::Ollama => "ollama",
            Provider::Acp => "acp",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic",
            Provider::Openai => "OpenAI",
            Provider::OpenaiCompatible => "OpenAI-совместимый",
            Provider::Ollama => "Ollama",
            Provider::Acp => "Агент (ACP)",
        }
    }

    /// A starting point for a new `[[ai.agents]]` entry.
    pub fn template(self) -> AgentSettings {
        let mut agent = AgentSettings {
            name: self.label().to_owned(),
            provider: self,
            model: None,
            endpoint: None,
            api_key_env: None,
            command: None,
            args: Vec::new(),
        };
        match self {
            Provider::Anthropic => {
                agent.model = Some("claude-sonnet-5-5".into());
                agent.api_key_env = Some("ANTHROPIC_API_KEY".into());
            }
            Provider::Openai => {
                agent.model = Some("gpt-5".into());
                agent.api_key_env = Some("OPENAI_API_KEY".into());
            }
            Provider::OpenaiCompatible => {
                agent.endpoint = Some("http://localhost:8080/v1".into());
                agent.api_key_env = Some("OPENAI_API_KEY".into());
            }
            Provider::Ollama => {
                agent.model = Some("qwen3-coder".into());
                agent.endpoint = Some("http://localhost:11434".into());
            }
            Provider::Acp => {
                agent.name = "Claude Code".into();
                agent.command = Some("claude-code-acp".into());
            }
        }
        agent
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            ui: UiSettings::default(),
            editor: EditorSettings::default(),
            languages: BTreeMap::new(),
            terminal: TerminalSettings::default(),
            ai: AiSettings::default(),
            github: GithubSettings::default(),
            general: GeneralSettings::default(),
            search: SearchSettings::default(),
            files: FilesSettings::default(),
            layout: LayoutSettings::default(),
            git: GitSettings::default(),
            discord: DiscordSettings::default(),
            sync: SyncSettings::default(),
        }
    }
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            language: None,
            keymap: None,
            font_family: None,
            font_size: 13.0,
        }
    }
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size: 14.0,
            line_height: 1.5,
            tab_size: 4,
            line_numbers: true,
            relative_line_numbers: false,
            highlight_current_line: true,
            cursor_shape: CursorShape::Bar,
            cursor_blink: true,
            scroll_beyond_last_line: true,
            minimap: true,
        }
    }
}

impl Default for LanguageSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            path_suffixes: Vec::new(),
            tab_size: None,
        }
    }
}

pub const FONT_SIZE_RANGE: (f32, f32) = (8.0, 40.0);
pub const LINE_HEIGHT_RANGE: (f32, f32) = (1.0, 2.5);
pub const TAB_SIZE_RANGE: (usize, usize) = (1, 16);
pub const AUTOSAVE_DELAY_RANGE: (u64, u64) = (200, 60_000);
pub const SCROLLBACK_RANGE: (usize, usize) = (100, 100_000);

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("{0}")]
    Parse(#[from] toml::de::Error),
    #[error("{0}")]
    Edit(#[from] toml_edit::TomlError),
}

impl Settings {
    /// Parses the file and clamps values to sane ranges.
    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        let mut settings: Settings = toml::from_str(text)?;
        let (min, max) = FONT_SIZE_RANGE;
        settings.ui.font_size = settings.ui.font_size.clamp(min, max);
        settings.editor.font_size = settings.editor.font_size.clamp(min, max);
        settings.terminal.font_size = settings.terminal.font_size.map(|s| s.clamp(min, max));
        let (min, max) = LINE_HEIGHT_RANGE;
        settings.editor.line_height = settings.editor.line_height.clamp(min, max);
        settings.terminal.line_height = settings.terminal.line_height.clamp(min, max);
        let (min, max) = AUTOSAVE_DELAY_RANGE;
        settings.general.autosave_delay_ms = settings.general.autosave_delay_ms.clamp(min, max);
        let (min, max) = SCROLLBACK_RANGE;
        settings.terminal.scrollback = settings.terminal.scrollback.clamp(min, max);
        let (min, max) = TAB_SIZE_RANGE;
        settings.editor.tab_size = settings.editor.tab_size.clamp(min, max);
        for language in settings.languages.values_mut() {
            language.tab_size = language.tab_size.map(|t| t.clamp(min, max));
        }
        Ok(settings)
    }

    pub fn language(&self, name: &str) -> LanguageSettings {
        self.languages.get(name).cloned().unwrap_or_default()
    }

    pub fn tab_size(&self, language: Option<&str>) -> usize {
        language
            .and_then(|name| self.languages.get(name)?.tab_size)
            .unwrap_or(self.editor.tab_size)
    }

    pub fn agent_key_status(agent: &AgentSettings) -> KeyStatus {
        match &agent.api_key_env {
            None => KeyStatus::NotNeeded,
            Some(var) if std::env::var_os(var).is_some_and(|v| !v.is_empty()) => KeyStatus::Found,
            Some(_) => KeyStatus::Missing,
        }
    }
}

/// Tells which settings differ from the defaults.
pub struct Changes {
    now: toml::Table,
    default: toml::Table,
}

impl Changes {
    pub fn new(settings: &Settings) -> Self {
        let table = |s: &Settings| toml::Table::try_from(s).unwrap_or_default();
        Self {
            now: table(settings),
            default: table(&Settings::default()),
        }
    }

    pub fn contains(&self, path: &[String]) -> bool {
        lookup(&self.now, path) != lookup(&self.default, path)
    }
}

fn lookup<'a>(table: &'a toml::Table, path: &[String]) -> Option<&'a toml::Value> {
    let (first, rest) = path.split_first()?;
    rest.iter()
        .try_fold(table.get(first)?, |value, key| value.get(key))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStatus {
    NotNeeded,
    Found,
    Missing,
}

/// Comment-preserving edits of the settings file.
pub struct SettingsFile {
    doc: DocumentMut,
}

impl SettingsFile {
    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        Ok(Self { doc: text.parse()? })
    }

    /// Sets `path` (like `["editor", "font_size"]`), creating tables on the way.
    pub fn set(&mut self, path: &[&str], value: impl Into<toml_edit::Value>) {
        let (key, tables) = path.split_last().expect("empty settings path");
        let table = self.table_mut(tables);
        match table.get_mut(key).and_then(Item::as_value_mut) {
            // keep the decor, i.e. a trailing comment on the same line
            Some(existing) => {
                let decor = existing.decor().clone();
                *existing = value.into();
                *existing.decor_mut() = decor;
            }
            None => {
                table.insert(key, Item::Value(value.into()));
            }
        }
    }

    pub fn remove(&mut self, path: &[&str]) {
        let (key, tables) = path.split_last().expect("empty settings path");
        self.table_mut(tables).remove(key);
    }

    pub fn push_agent(&mut self, agent: &AgentSettings) {
        let mut table = Table::new();
        table.insert("name", agent.name.as_str().into());
        table.insert("provider", agent.provider.key().into());
        let optional = [
            ("model", &agent.model),
            ("endpoint", &agent.endpoint),
            ("api_key_env", &agent.api_key_env),
            ("command", &agent.command),
        ];
        for (key, value) in optional {
            if let Some(value) = value {
                table.insert(key, value.as_str().into());
            }
        }
        let ai = self.table_mut(&["ai"]);
        let agents = ai
            .entry("agents")
            .or_insert(Item::ArrayOfTables(Default::default()));
        if let Some(agents) = agents.as_array_of_tables_mut() {
            agents.push(table);
        }
    }

    pub fn remove_agent(&mut self, index: usize) {
        let ai = self.table_mut(&["ai"]);
        if let Some(agents) = ai.get_mut("agents").and_then(Item::as_array_of_tables_mut) {
            if index < agents.len() {
                agents.remove(index);
            }
        }
    }

    fn table_mut(&mut self, path: &[&str]) -> &mut Table {
        let mut table = self.doc.as_table_mut();
        for name in path {
            let item = table.entry(name).or_insert_with(|| {
                let mut t = Table::new();
                t.set_implicit(true);
                Item::Table(t)
            });
            if !item.is_table() {
                *item = Item::Table(Table::new());
            }
            table = item.as_table_mut().unwrap();
        }
        table
    }
}

impl std::fmt::Display for SettingsFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.doc.fmt(f)
    }
}

/// Written when the user opens settings for the first time.
pub const DEFAULT_FILE: &str = r#"# Настройки ReiCod. Меняются сразу после сохранения.
# Всё, чего здесь нет, берётся по умолчанию.

# theme = "dark"            # dark | light

[general]
# autosave = "off"          # off | on_focus_change | after_delay
# autosave_delay_ms = 1000
# check_for_updates = true

[ui]
# language = "ru"           # ru | en | uk, по умолчанию как в системе
# keymap = "jetbrains"      # vscode | jetbrains | sublime
# font_family = "Segoe UI"
# font_size = 13

[github]
# client_id = "Ov23li..."   # своё OAuth-приложение с device flow вместо приложения ReiCod

[editor]
# font_family = "JetBrains Mono"
# font_size = 14
# line_height = 1.5
# tab_size = 4
# line_numbers = true
# relative_line_numbers = false
# highlight_current_line = true
# cursor_shape = "bar"      # bar | block | underline
# cursor_blink = true
# scroll_beyond_last_line = true
# minimap = true

[search]                    # как начинается поиск (Ctrl+F)
# case_sensitive = false
# whole_word = false
# regex = false
# smartcase = false         # учитывать регистр, если в запросе есть заглавная
# wrap = true               # после последнего совпадения — снова первое

[files]
# show_ignored = false      # показывать то, что скрывает .gitignore

[layout]
# status_bar = true
# cursor_position = true
# line_endings = true
# encoding = true
# language = true
# project_button = true
# account_button = true
# snow = true                 # on the start screen around New Year

[git]
# branch_button = true
# worktree_button = true
# gutter = true             # полоски у изменённых строк
# inline_blame = true       # кто и когда менял строку с курсором

# Синхронизация через аккаунт GitHub
[sync]
# settings = true           # этот файл в секретном gist, одинаковый на всех компьютерах
# notes_folder = ""         # папка заметок в приватном репозитории reicod-notes;
                            # пусто — «Документы/ReiCod Notes»

# Статус в Discord. Переменные: {file} {path} {extension} {language} {project}
# {branch} {line} {column} {lines} {app} {version}; [ … ] пропадает, если
# переменная внутри пустая.
[discord]
# enabled = true
# details = "Редактирует {file}"
# state = "Проект {project}[ · {branch}]"
# elapsed = "app"           # app | file | off

# Свои настройки для языка:
# [languages.Rust]
# tab_size = 4
# path_suffixes = ["rs.in"]
# enabled = true

# [terminal]
# shell = "pwsh.exe"
# args = ["-NoLogo"]
# font_size = 13
# line_height = 1.3
# cursor_shape = "block"    # block | bar | underline
# scrollback = 10000
# working_directory = "project"   # project | home

# ИИ-агенты. Ключи не храним в файле, только имя переменной окружения.
# [ai]
# default_agent = "Claude"
#
# [[ai.agents]]
# name = "Claude"
# provider = "anthropic"    # anthropic | openai | openai_compatible | ollama | acp
# model = "claude-sonnet-5-5"
# api_key_env = "ANTHROPIC_API_KEY"
"#;

/// `%APPDATA%\ReiCod` on Windows, `~/Library/Application Support/ReiCod` on macOS,
/// `$XDG_CONFIG_HOME/reicod` elsewhere.
/// Where settings, languages and themes live. A `data` folder next to the
/// executable wins (the installer creates one, so everything stays in the
/// install folder); otherwise the usual per-user config folder.
pub fn config_dir() -> Option<PathBuf> {
    portable_dir().or_else(user_config_dir)
}

fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let data = exe.parent()?.join("data");
    data.is_dir().then_some(data)
}

fn user_config_dir() -> Option<PathBuf> {
    let env = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        env("APPDATA").map(|d| d.join("ReiCod"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|d| d.join("Library/Application Support/ReiCod"))
    } else {
        env("XDG_CONFIG_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".config")))
            .map(|d| d.join("reicod"))
    }
}

pub fn settings_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("settings.toml"))
}

/// User languages: `<config>/languages/<name>/config.toml` + `highlights.scm`.
pub fn extensions_dir() -> Option<PathBuf> {
    config_dir().map(|d| d.join("languages"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_changed_settings() {
        let changed = |text: &str, path: &str| {
            let path: Vec<String> = path.split('.').map(str::to_owned).collect();
            Changes::new(&Settings::parse(text).unwrap()).contains(&path)
        };
        assert!(changed("[editor]\ntab_size = 2", "editor.tab_size"));
        assert!(!changed("[editor]\ntab_size = 2", "editor.minimap"));
        // written down, but the same as the default
        assert!(!changed("[editor]\ntab_size = 4", "editor.tab_size"));
        assert!(changed("theme = \"light\"", "theme"));
        // no value by default
        assert!(changed("[ui]\nlanguage = \"uk\"", "ui.language"));
        assert!(!changed("", "ui.language"));
    }

    #[test]
    fn empty_and_default_file_give_defaults() {
        assert_eq!(Settings::parse("").unwrap(), Settings::default());
        assert_eq!(Settings::parse(DEFAULT_FILE).unwrap(), Settings::default());
    }

    #[test]
    fn terminal_section() {
        let settings =
            Settings::parse("[terminal]\nshell = \"bash\"\nargs = [\"-l\"]\nfont_size = 99")
                .unwrap();
        assert_eq!(settings.terminal.shell.as_deref(), Some("bash"));
        assert_eq!(settings.terminal.args, ["-l"]);
        assert_eq!(settings.terminal.font_size, Some(FONT_SIZE_RANGE.1));
        assert_eq!(
            Settings::parse("").unwrap().terminal,
            TerminalSettings::default()
        );
    }

    #[test]
    fn parses_and_clamps() {
        let settings = Settings::parse(
            r#"
            theme = "light"
            [editor]
            font_size = 200
            tab_size = 2
            [languages.Python]
            tab_size = 0
            path_suffixes = ["pyx"]
            [[ai.agents]]
            name = "local"
            provider = "ollama"
            model = "qwen3-coder"
            "#,
        )
        .unwrap();
        assert_eq!(settings.theme, ThemeMode::Light);
        assert_eq!(settings.editor.font_size, 40.0);
        assert_eq!(settings.tab_size(Some("Python")), 1);
        assert_eq!(settings.tab_size(Some("Rust")), 2);
        assert_eq!(settings.tab_size(None), 2);
        assert_eq!(settings.language("Python").path_suffixes, ["pyx"]);
        assert!(settings.language("Go").enabled);
        assert_eq!(settings.ai.agents[0].provider, Provider::Ollama);
    }

    #[test]
    fn new_sections() {
        let settings = Settings::parse(
            r#"
            [general]
            autosave = "after_delay"
            autosave_delay_ms = 5
            [editor]
            cursor_shape = "block"
            line_numbers = false
            [search]
            smartcase = true
            [terminal]
            scrollback = 99999999
            working_directory = "home"
            [layout]
            status_bar = false
            [git]
            branch_button = false
            "#,
        )
        .unwrap();
        assert_eq!(settings.general.autosave, Autosave::AfterDelay);
        assert_eq!(settings.general.autosave_delay_ms, AUTOSAVE_DELAY_RANGE.0);
        assert_eq!(settings.editor.cursor_shape, CursorShape::Block);
        assert!(!settings.editor.line_numbers && settings.editor.highlight_current_line);
        assert!(settings.search.smartcase && settings.search.wrap);
        assert_eq!(settings.terminal.scrollback, SCROLLBACK_RANGE.1);
        assert_eq!(settings.terminal.working_directory, WorkingDirectory::Home);
        assert!(!settings.layout.status_bar && settings.layout.language);
        assert!(!settings.git.branch_button && settings.git.worktree_button);
        assert!(!settings.files.show_ignored);
        let discord =
            Settings::parse("[discord]\nenabled = false\ndetails = \"{file}\"\nelapsed = \"off\"")
                .unwrap();
        assert_eq!(discord.discord.enabled, Some(false));
        assert_eq!(discord.discord.details.as_deref(), Some("{file}"));
        assert_eq!(discord.discord.elapsed, Some(Elapsed::Off));
        assert_eq!(discord.discord.state, None);
    }

    #[test]
    fn rejects_bad_values() {
        assert!(Settings::parse("theme = \"pink\"").is_err());
        assert!(Settings::parse("[editor]\nfont_size = \"big\"").is_err());
    }

    #[test]
    fn edits_keep_comments() {
        let mut file = SettingsFile::parse(
            "# mine\ntheme = \"dark\" # keep me\n\n[editor]\n# size\nfont_size = 14\n",
        )
        .unwrap();
        file.set(&["theme"], "light");
        file.set(&["editor", "font_size"], 16.0);
        file.set(&["languages", "Rust", "enabled"], false);
        let text = file.to_string();
        assert!(
            text.starts_with("# mine\ntheme = \"light\" # keep me\n"),
            "{text}"
        );
        assert!(text.contains("# size\nfont_size = 16.0\n"), "{text}");

        let settings = Settings::parse(&text).unwrap();
        assert_eq!(settings.theme, ThemeMode::Light);
        assert_eq!(settings.editor.font_size, 16.0);
        assert!(!settings.language("Rust").enabled);
    }

    #[test]
    fn adds_and_removes_agents() {
        let mut file = SettingsFile::parse(DEFAULT_FILE).unwrap();
        file.push_agent(&Provider::Anthropic.template());
        file.push_agent(&Provider::Ollama.template());
        file.set(&["ai", "default_agent"], "Ollama");
        let settings = Settings::parse(&file.to_string()).unwrap();
        assert_eq!(settings.ai.agents.len(), 2);
        assert_eq!(settings.ai.default_agent.as_deref(), Some("Ollama"));
        assert_eq!(
            settings.ai.agents[0].api_key_env.as_deref(),
            Some("ANTHROPIC_API_KEY")
        );

        file.remove_agent(0);
        let settings = Settings::parse(&file.to_string()).unwrap();
        assert_eq!(settings.ai.agents.len(), 1);
        assert_eq!(settings.ai.agents[0].provider, Provider::Ollama);
    }
}
