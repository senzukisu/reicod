//! Editor core: buffer, selection, edits, history. No UI dependencies.

pub mod buffer;
pub mod history;
pub mod selection;
pub mod state;

pub use buffer::{Buffer, BufferError, LineEnding, TextEdit};
pub use selection::Selection;
pub use state::EditorState;
