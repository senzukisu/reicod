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
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    /// Program to run; by default PowerShell on Windows, `$SHELL` elsewhere.
    pub shell: Option<String>,
    pub args: Vec<String>,
    /// Editor font when not set.
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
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

[ui]
# language = "ru"           # ru | en, по умолчанию как в системе
# keymap = "jetbrains"      # vscode | jetbrains | sublime
# font_family = "Segoe UI"
# font_size = 13

[github]
# client_id = "Ov23li..."   # своё OAuth-приложение с device flow; без него вход идёт через gh CLI

[editor]
# font_family = "JetBrains Mono"
# font_size = 14
# line_height = 1.5
# tab_size = 4

# Свои настройки для языка:
# [languages.Rust]
# tab_size = 4
# path_suffixes = ["rs.in"]
# enabled = true

# [terminal]
# shell = "pwsh.exe"
# args = ["-NoLogo"]
# font_size = 13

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
