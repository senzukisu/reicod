use std::path::Path;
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
}

pub struct Language {
    pub config: LanguageConfig,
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

    fn matches(&self, path: &Path) -> bool {
        let file_name = path.file_name().and_then(|n| n.to_str());
        let extension = path.extension().and_then(|e| e.to_str());
        self.config.path_suffixes.iter().any(|suffix| {
            Some(suffix.as_str()) == file_name
                || extension.is_some_and(|ext| ext.eq_ignore_ascii_case(suffix))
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
                .add(config, None)
                .unwrap_or_else(|err| panic!("languages/{dir}: {err}"));
        }
        registry
    }

    /// Adds a language from its `config.toml`. Without `highlights` the query that
    /// ships with the grammar is used.
    pub fn add(&mut self, config: &str, highlights: Option<&str>) -> Result<(), LanguageError> {
        let config: LanguageConfig =
            toml::from_str(config).map_err(|err| LanguageError::Config("?".into(), err))?;
        let Some((grammar, default_highlights)) = grammar(&config.grammar) else {
            return Err(LanguageError::UnknownGrammar(config.name, config.grammar));
        };
        self.languages.push(Arc::new(Language {
            highlights_source: highlights.map(str::to_owned).unwrap_or(default_highlights),
            config,
            grammar,
            highlights: OnceLock::new(),
        }));
        Ok(())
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
            )
            .unwrap();
        let rust = registry.for_path(Path::new("a.rs")).unwrap();
        assert_eq!(rust.name(), "Rust (mine)");
        assert!(rust.highlights().is_ok());

        let err = registry.add("name = \"X\"\ngrammar = \"nope\"", None);
        assert!(matches!(err, Err(LanguageError::UnknownGrammar(..))));
    }
}
