//! Ядро редактора ReiCod: буфер, выделение, правки, история.
//! Не зависит от UI — тестируется обычным `cargo test -p reicod-editor`.

pub mod buffer;
pub mod history;
pub mod selection;
pub mod state;

pub use buffer::{Buffer, BufferError, LineEnding};
pub use selection::Selection;
pub use state::EditorState;
