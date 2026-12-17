//! Notes: a folder of Markdown files tied together by `[[wiki links]]` and
//! `#tags`. `parse` reads one note, `Vault` indexes a folder of them.
//! No UI here, so it is all plain functions with tests.

pub mod code;
pub mod complete;
pub mod markdown;
mod parse;
mod vault;

pub use parse::{parse, Heading, Link, Note};
pub use vault::{Backlink, Vault};

/// Notes are Markdown files.
pub fn is_note(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
}
