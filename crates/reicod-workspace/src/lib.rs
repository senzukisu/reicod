//! Project model: file tree and a bit of git info. No UI here.

pub mod file_tree;
pub mod git;

pub use file_tree::{FileTree, VisibleEntry};
