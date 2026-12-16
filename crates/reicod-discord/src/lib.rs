//! Discord Rich Presence: "Editing main.rs · ReiCod" on your Discord profile.
//! No UI here: templates with `{variables}`, the activity Discord takes, and
//! a background thread that talks to the Discord app over its local IPC pipe.

mod ipc;
mod presence;
mod template;

pub use presence::{Activity, Button, Presence};
pub use template::{render, Vars, VARIABLES};
