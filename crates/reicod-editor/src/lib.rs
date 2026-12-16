//! Editor core: buffer, selection, edits, history. No UI dependencies.

pub mod buffer;
pub mod diff;
pub mod history;
pub mod search;
pub mod selection;
pub mod state;

pub use buffer::{Buffer, BufferError, LineEnding, TextEdit};
pub use search::SearchQuery;
pub use selection::Selection;
pub use state::EditorState;
