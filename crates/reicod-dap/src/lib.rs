//! Debugging through the Debug Adapter Protocol: the same protocol VS Code
//! and Zed speak, so any DAP adapter works. This crate has no UI: the wire
//! format, a client that talks to an adapter process, the adapters ReiCod
//! knows how to start, and `.reicod/debug.toml`.

mod client;
mod config;
mod protocol;
mod types;

pub use client::{AdapterCommand, Client, Event, Incoming, Response};
pub use config::{infer, load, AdapterKind, Config, CONFIG_FILE};
pub use protocol::{encode, Decoder};
pub use types::{set_breakpoints_args, Scope, StackFrame, Thread, Variable};

/// Finds a program on PATH, trying the Windows extensions too.
pub fn which(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT".to_owned())
            .split(';')
            .map(|e| e.to_ascii_lowercase())
            .chain([String::new()])
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&path).find_map(|dir| {
        exts.iter()
            .map(|ext| dir.join(format!("{name}{ext}")))
            .find(|p| p.is_file())
    })
}
