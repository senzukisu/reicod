//! What to show, and a thread that keeps Discord up to date without
//! flooding it: Discord drops updates sent faster than about one in 4 s, so
//! changes in between are merged into the next one.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::ipc::Connection;

const MIN_INTERVAL: Duration = Duration::from_secs(4);
/// How often to look for Discord when it isn't running.
const RETRY: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Button {
    pub label: String,
    pub url: String,
}

/// One Discord activity. Empty strings are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Activity {
    pub details: String,
    pub state: String,
    /// An asset key of the Discord app, or an https URL.
    pub large_image: String,
    pub large_text: String,
    pub small_image: String,
    pub small_text: String,
    /// Unix seconds; Discord shows "00:12 elapsed" from it.
    pub start: Option<i64>,
    pub buttons: Vec<Button>,
}

impl Activity {
    pub fn to_json(&self) -> Value {
        // Discord rejects fields shorter than 2 or longer than 128 chars
        let field = |s: &str| -> Option<String> {
            let s = s.trim();
            match s.chars().count() {
                0 => None,
                1 => Some(format!("{s} ")),
                n if n > 128 => Some(s.chars().take(127).chain(['…']).collect()),
                _ => Some(s.to_owned()),
            }
        };
        let mut activity = Map::new();
        for (key, value) in [("details", &self.details), ("state", &self.state)] {
            if let Some(v) = field(value) {
                activity.insert(key.into(), v.into());
            }
        }
        let mut assets = Map::new();
        for (key, value) in [
            ("large_image", &self.large_image),
            ("large_text", &self.large_text),
            ("small_image", &self.small_image),
            ("small_text", &self.small_text),
        ] {
            if let Some(v) = field(value) {
                assets.insert(key.into(), v.into());
            }
        }
        if !assets.is_empty() {
            activity.insert("assets".into(), assets.into());
        }
        if let Some(start) = self.start {
            activity.insert("timestamps".into(), json!({"start": start}));
        }
        let buttons: Vec<Value> = self
            .buttons
            .iter()
            .filter(|b| !b.label.trim().is_empty() && b.url.starts_with("http"))
            .take(2)
            .map(|b| {
                let label: String = b.label.trim().chars().take(32).collect();
                json!({"label": label, "url": b.url.trim()})
            })
            .collect();
        if !buttons.is_empty() {
            activity.insert("buttons".into(), buttons.into());
        }
        Value::Object(activity)
    }
}

enum Command {
    /// `None` clears it.
    Show(String, Option<Activity>),
}

/// The handle the app keeps. Dropping it clears the presence.
pub struct Presence {
    tx: Sender<Command>,
    last: Option<(String, Option<Activity>)>,
}

impl Default for Presence {
    fn default() -> Self {
        Self::new()
    }
}

impl Presence {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("discord".into())
            .spawn(move || worker(rx))
            .expect("spawn the discord thread");
        Self { tx, last: None }
    }

    /// Shows `activity` under the Discord app `client_id`, or clears it with
    /// `None`. Cheap to call often: only changes go to the thread.
    pub fn set(&mut self, client_id: &str, activity: Option<Activity>) {
        let next = (client_id.to_owned(), activity);
        if self.last.as_ref() == Some(&next) {
            return;
        }
        self.last = Some(next.clone());
        let _ = self.tx.send(Command::Show(next.0, next.1));
    }
}

fn worker(rx: Receiver<Command>) {
    let mut connection: Option<(String, Connection)> = None;
    let mut wanted: Option<(String, Option<Activity>)> = None;
    let mut sent: Option<(String, Option<Activity>)> = None;
    let mut last_send = Instant::now() - MIN_INTERVAL;
    let mut last_attempt: Option<Instant> = None;

    loop {
        let timeout = if wanted != sent {
            MIN_INTERVAL
                .saturating_sub(last_send.elapsed())
                .max(Duration::from_millis(50))
        } else {
            Duration::from_secs(3600)
        };
        match rx.recv_timeout(timeout) {
            Ok(Command::Show(id, activity)) => {
                wanted = Some((id, activity));
                // gather a burst of changes into one update
                while let Ok(Command::Show(id, activity)) = rx.try_recv() {
                    wanted = Some((id, activity));
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if wanted == sent || last_send.elapsed() < MIN_INTERVAL {
            continue;
        }
        let Some((client_id, activity)) = wanted.clone() else {
            continue;
        };

        // a new app ID means a new connection
        if connection.as_ref().is_some_and(|(id, _)| *id != client_id) {
            connection = None;
        }
        if client_id.is_empty() || activity.is_none() {
            // nothing to show: dropping the connection clears it in Discord
            connection = None;
            sent = wanted.clone();
            continue;
        }
        if connection.is_none() {
            if last_attempt.is_some_and(|t| t.elapsed() < RETRY) {
                continue;
            }
            last_attempt = Some(Instant::now());
            match Connection::open(&client_id) {
                Ok(c) => connection = Some((client_id.clone(), c)),
                Err(err) => {
                    log::debug!("discord: {err}");
                    continue;
                }
            }
        }
        let (_, c) = connection.as_mut().expect("connected above");
        last_send = Instant::now();
        let payload = activity.as_ref().map_or(Value::Null, Activity::to_json);
        match c.set_activity(payload) {
            Ok(()) => sent = wanted.clone(),
            Err(err) => {
                log::debug!("discord: {err}");
                connection = None;
            }
        }
    }
    // the app is closing: let Discord clear it
    if let Some((_, mut c)) = connection {
        let _ = c.set_activity(Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_json() {
        let activity = Activity {
            details: "Editing main.rs".into(),
            state: "x".into(),
            large_image: "https://example.com/icon.png".into(),
            start: Some(100),
            buttons: vec![
                Button {
                    label: "ReiCod".into(),
                    url: "https://senzukisu.github.io/reicod/".into(),
                },
                Button {
                    label: "bad".into(),
                    url: "javascript:1".into(),
                },
                Button {
                    label: String::new(),
                    url: "https://x.dev".into(),
                },
            ],
            ..Default::default()
        };
        let json = activity.to_json();
        assert_eq!(json["details"], "Editing main.rs");
        assert_eq!(json["state"], "x ", "padded to Discord's 2 characters");
        assert_eq!(
            json["assets"]["large_image"],
            "https://example.com/icon.png"
        );
        assert!(json["assets"].get("small_image").is_none());
        assert_eq!(json["timestamps"]["start"], 100);
        assert_eq!(json["buttons"].as_array().unwrap().len(), 1);

        let long = Activity {
            details: "a".repeat(200),
            ..Default::default()
        }
        .to_json();
        assert_eq!(long["details"].as_str().unwrap().chars().count(), 128);
        assert_eq!(Activity::default().to_json(), json!({}));
    }
}
