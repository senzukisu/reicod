//! Project model: file tree, pane layout and a bit of git info. No UI here.

pub mod file_tree;
pub mod fuzzy;
pub mod git;
pub mod git_cli;
pub mod git_status;
pub mod notes_sync;
pub mod pane_group;
pub mod project_search;

pub use file_tree::{FileTree, VisibleEntry};
