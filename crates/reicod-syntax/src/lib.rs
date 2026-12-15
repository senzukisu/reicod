//! Language detection and syntax highlighting on top of tree-sitter.
//!
//! Each language is a `languages/<name>/config.toml` plus an optional
//! `highlights.scm`; the grammars themselves are compiled in for now.

mod highlight;
mod language;
mod syntax;

pub use highlight::{Highlight, HighlightId, HIGHLIGHT_NAMES};
pub use language::{Language, LanguageConfig, LanguageError, LanguageRegistry};
pub use syntax::Syntax;
