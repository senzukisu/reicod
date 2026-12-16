//! Terminal core: a shell in a PTY, the VT emulator (alacritty_terminal),
//! colors and key encoding. The UI only draws `Snapshot`s and sends bytes.

pub mod colors;
pub mod keys;
mod terminal;

pub use colors::{Palette, Rgb};
pub use keys::{Key, Modifiers};
pub use terminal::{
    default_shell, CursorShape, Snapshot, SnapshotCell, Terminal, TerminalEvent, TerminalOptions,
};
