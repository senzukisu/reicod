use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::Deserialize;
use tree_sitter::Query;

use crate::highlight::HighlightMap;

/// `languages/<name>/config.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct LanguageConfig {
    pub name: String,
    pub grammar: String,
    /// File extensions or whole file names (`rs`, `Cargo.lock`).
    #[serde(default)]
    pub path_suffixes: Vec<String>,
    #[serde(default)]
    pub line_comment: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum LanguageError {
    #[error("{0}: bad config.toml: {1}")]
    Config(String, toml::de::Error),
    #[error("{0}: unknown grammar `{1}`")]
    UnknownGrammar(String, String),
    #[error("{0}: highlights query: {1}")]
    Query(String, tree_sitter::QueryError),
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
}

pub struct Language {
    pub config: LanguageConfig,
    /// Directory of a user language, `None` for built-in ones.
    pub dir: Option<PathBuf>,
    grammar: tree_sitter::Language,
    highlights_source: String,
    /// Compiled on first use, it takes a few ms per language.
    highlights: OnceLock<Result<(Query, HighlightMap), Arc<LanguageError>>>,
}

impl Language {
    pub fn name(&self) -> &str {
        &self.config.name
    }

    pub fn grammar(&self) -> &tree_sitter::Language {
        &self.grammar
    }

    pub(crate) fn highlights(&self) -> Result<&(Query, HighlightMap), Arc<LanguageError>> {
        self.highlights
            .get_or_init(|| {
                let query = Query::new(&self.grammar, &self.highlights_source)
                    .map_err(|err| Arc::new(LanguageError::Query(self.config.name.clone(), err)))?;
                let map = HighlightMap::new(query.capture_names());
                Ok((query, map))
            })
            .as_ref()
            .map_err(Arc::clone)
    }

    /// `Cargo.lock` matches the whole name, `rs` or `rs.in` match the end after a dot.
    fn matches(&self, path: &Path) -> bool {
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        let lower = file_name.to_lowercase();
        self.config.path_suffixes.iter().any(|suffix| {
            file_name == suffix
                || lower
                    .strip_suffix(&suffix.to_lowercase())
                    .is_some_and(|rest| rest.len() > 0 && rest.ends_with('.'))
        })
    }
}

impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Language")
            .field("name", &self.config.name)
            .finish()
    }
}

pub struct LanguageRegistry {
    languages: Vec<Arc<Language>>,
}

const BUILTIN: &[(&str, &str)] = &[
    ("rust", include_str!("../languages/rust/config.toml")),
    ("toml", include_str!("../languages/toml/config.toml")),
    ("json", include_str!("../languages/json/config.toml")),
    ("python", include_str!("../languages/python/config.toml")),
    (
        "javascript",
        include_str!("../languages/javascript/config.toml"),
    ),
    (
        "typescript",
        include_str!("../languages/typescript/config.toml"),
    ),
    ("tsx", include_str!("../languages/tsx/config.toml")),
];

impl LanguageRegistry {
    pub fn empty() -> Self {
        Self {
            languages: Vec::new(),
        }
    }

    /// Languages bundled with ReiCod. Panics on a broken config, that's a bug in the repo.
    pub fn builtin() -> Self {
        let mut registry = Self::empty();
        for (dir, config) in BUILTIN {
            registry
                .add(config, None, None)
                .unwrap_or_else(|err| panic!("languages/{dir}: {err}"));
        }
        registry
    }

    /// Adds a language from its `config.toml`. Without `highlights` the query that
    /// ships with the grammar is used.
    pub fn add(
        &mut self,
        config: &str,
        highlights: Option<&str>,
        dir: Option<PathBuf>,
    ) -> Result<(), LanguageError> {
        let config: LanguageConfig =
            toml::from_str(config).map_err(|err| LanguageError::Config("?".into(), err))?;
        let Some((grammar, default_highlights)) = grammar(&config.grammar) else {
            return Err(LanguageError::UnknownGrammar(config.name, config.grammar));
        };
        self.languages.push(Arc::new(Language {
            highlights_source: highlights.map(str::to_owned).unwrap_or(default_highlights),
            config,
            dir,
            grammar,
            highlights: OnceLock::new(),
        }));
        Ok(())
    }

    /// Loads `<dir>/<name>/config.toml` (+ `highlights.scm`) for every subdirectory.
    /// Broken languages are skipped and reported.
    pub fn load_dir(&mut self, dir: &Path) -> Vec<LanguageError> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();

        let mut errors = Vec::new();
        for dir in dirs {
            let config_path = dir.join("config.toml");
            let config = match std::fs::read_to_string(&config_path) {
                Ok(config) => config,
                Err(err) => {
                    errors.push(LanguageError::Io(config_path, err));
                    continue;
                }
            };
            let highlights = std::fs::read_to_string(dir.join("highlights.scm")).ok();
            let result = self.add(&config, highlights.as_deref(), Some(dir.clone()));
            if let Err(err) = result {
                errors.push(match err {
                    LanguageError::Config(_, e) => {
                        LanguageError::Config(dir.display().to_string(), e)
                    }
                    other => other,
                });
            }
        }
        errors
    }

    /// Applies user settings. Call on a fresh registry, before languages are shared.
    pub fn configure(&mut self, name: &str, enabled: bool, extra_suffixes: &[String]) {
        if !enabled {
            self.languages
                .retain(|l| !l.name().eq_ignore_ascii_case(name));
            return;
        }
        for language in &mut self.languages {
            if language.name().eq_ignore_ascii_case(name) {
                if let Some(language) = Arc::get_mut(language) {
                    language
                        .config
                        .path_suffixes
                        .extend(extra_suffixes.iter().cloned());
                }
            }
        }
    }

    pub fn for_path(&self, path: &Path) -> Option<Arc<Language>> {
        // later entries win, so user languages can override built-in ones
        self.languages
            .iter()
            .rev()
            .find(|l| l.matches(path))
            .cloned()
    }

    pub fn by_name(&self, name: &str) -> Option<Arc<Language>> {
        self.languages
            .iter()
            .rev()
            .find(|l| l.name().eq_ignore_ascii_case(name))
            .cloned()
    }

    pub fn languages(&self) -> impl Iterator<Item = &Arc<Language>> {
        self.languages.iter()
    }
}

/// Grammars compiled into the binary, with their default highlight queries.
fn grammar(name: &str) -> Option<(tree_sitter::Language, String)> {
    use tree_sitter_javascript as js;
    use tree_sitter_typescript as ts;

    let (language, highlights) = match name {
        "rust" => (
            tree_sitter_rust::LANGUAGE,
            tree_sitter_rust::HIGHLIGHTS_QUERY.to_owned(),
        ),
        "toml" => (
            tree_sitter_toml_ng::LANGUAGE,
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY.to_owned(),
        ),
        "json" => (
            tree_sitter_json::LANGUAGE,
            tree_sitter_json::HIGHLIGHTS_QUERY.to_owned(),
        ),
        "python" => (
            tree_sitter_python::LANGUAGE,
            tree_sitter_python::HIGHLIGHTS_QUERY.to_owned(),
        ),
        "javascript" => (
            js::LANGUAGE,
            [js::HIGHLIGHT_QUERY, js::JSX_HIGHLIGHT_QUERY].join("\n"),
        ),
        // the typescript queries only add to the javascript ones
        "typescript" => (
            ts::LANGUAGE_TYPESCRIPT,
            [ts::HIGHLIGHTS_QUERY, js::HIGHLIGHT_QUERY].join("\n"),
        ),
        "tsx" => (
            ts::LANGUAGE_TSX,
            [
                ts::HIGHLIGHTS_QUERY,
                js::HIGHLIGHT_QUERY,
                js::JSX_HIGHLIGHT_QUERY,
            ]
            .join("\n"),
        ),
        _ => return None,
    };
    Some((language.into(), highlights))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_language_by_path() {
        let registry = LanguageRegistry::builtin();
        let name = |p: &str| registry.for_path(Path::new(p)).map(|l| l.name().to_owned());
        assert_eq!(name("src/main.rs").as_deref(), Some("Rust"));
        assert_eq!(name("Cargo.lock").as_deref(), Some("TOML"));
        assert_eq!(name("app/index.TSX").as_deref(), Some("TSX"));
        assert_eq!(name("scripts/build.py").as_deref(), Some("Python"));
        assert_eq!(name("README.md"), None);
        assert_eq!(name("Makefile"), None);
    }

    #[test]
    fn all_builtin_queries_compile() {
        for language in LanguageRegistry::builtin().languages() {
            if let Err(err) = language.highlights() {
                panic!("{err}");
            }
        }
    }

    #[test]
    fn user_language_overrides_builtin() {
        let mut registry = LanguageRegistry::builtin();
        registry
            .add(
                "name = \"Rust (mine)\"\ngrammar = \"rust\"\npath_suffixes = [\"rs\"]",
                Some("(line_comment) @comment"),
                None,
            )
            .unwrap();
        let rust = registry.for_path(Path::new("a.rs")).unwrap();
        assert_eq!(rust.name(), "Rust (mine)");
        assert!(rust.highlights().is_ok());

        let err = registry.add("name = \"X\"\ngrammar = \"nope\"", None, None);
        assert!(matches!(err, Err(LanguageError::UnknownGrammar(..))));
    }

    #[test]
    fn configure_and_load_dir() {
        let mut registry = LanguageRegistry::builtin();
        registry.configure("python", false, &[]);
        registry.configure("Rust", true, &["rs.in".to_owned()]);
        assert!(registry.for_path(Path::new("a.py")).is_none());
        assert_eq!(
            registry.for_path(Path::new("x.rs.in")).unwrap().name(),
            "Rust"
        );

        let root = std::env::temp_dir().join(format!("reicod-langs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("ron")).unwrap();
        std::fs::create_dir_all(root.join("broken")).unwrap();
        std::fs::write(
            root.join("ron/config.toml"),
            "name = \"RON\"\ngrammar = \"rust\"\npath_suffixes = [\"ron\"]",
        )
        .unwrap();
        std::fs::write(root.join("ron/highlights.scm"), "(string_literal) @string").unwrap();
        std::fs::write(root.join("broken/config.toml"), "name = ").unwrap();

        let errors = registry.load_dir(&root);
        assert_eq!(errors.len(), 1, "{errors:?}");
        let ron = registry.for_path(Path::new("a.ron")).unwrap();
        assert_eq!(ron.dir.as_deref(), Some(root.join("ron").as_path()));
        assert!(ron.highlights().is_ok());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
