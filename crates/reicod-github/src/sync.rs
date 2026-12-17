//! Deciding which way the settings go: this computer to the gist, or back.
//! Remembers what was synced last, so a change on either side is noticed.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncState {
    pub gist_id: Option<String>,
    /// `updated_at` of the gist after the last sync.
    pub remote_updated_at: Option<String>,
    /// `hash` of the local file after the last sync.
    pub local_hash: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// No gist yet: make one from this computer.
    Create,
    Upload,
    Download,
    Nothing,
}

/// `remote`: the gist's `updated_at`, `None` when there is no gist.
/// `local_is_newer` breaks the tie when both sides changed.
pub fn decide(
    state: &SyncState,
    local_hash: u64,
    remote: Option<&str>,
    local_is_newer: bool,
) -> Step {
    let Some(remote) = remote else {
        return Step::Create;
    };
    // first sync on this computer: take what the account has
    let Some(last_remote) = &state.remote_updated_at else {
        return Step::Download;
    };
    let remote_changed = last_remote != remote;
    let local_changed = state.local_hash != Some(local_hash);
    match (remote_changed, local_changed) {
        (false, false) => Step::Nothing,
        (false, true) => Step::Upload,
        (true, false) => Step::Download,
        (true, true) if local_is_newer => Step::Upload,
        (true, true) => Step::Download,
    }
}

/// FNV-1a: the same number on every computer and every build.
pub fn hash(text: &str) -> u64 {
    // line endings differ between computers, the settings don't
    text.replace("\r\n", "\n")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
        })
}

/// Seconds since 1970 from GitHub's `2026-12-17T10:00:00Z`.
pub fn parse_time(iso: &str) -> Option<i64> {
    let (date, time) = iso.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>());
    let (y, m, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut t = time.split(':').map(|p| p.parse::<f64>());
    let (h, min, s) = (t.next()?.ok()?, t.next()?.ok()?, t.next()?.ok()?);
    // days from civil date (Howard Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h as i64 * 3600 + min as i64 * 60 + s as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synced(remote: &str, local: &str) -> SyncState {
        SyncState {
            gist_id: Some("g".into()),
            remote_updated_at: Some(remote.into()),
            local_hash: Some(hash(local)),
        }
    }

    #[test]
    fn decides() {
        let state = synced("t1", "a");
        assert_eq!(decide(&state, hash("a"), None, false), Step::Create);
        assert_eq!(
            decide(&SyncState::default(), hash("a"), Some("t1"), true),
            Step::Download
        );
        assert_eq!(decide(&state, hash("a"), Some("t1"), false), Step::Nothing);
        assert_eq!(decide(&state, hash("b"), Some("t1"), false), Step::Upload);
        assert_eq!(decide(&state, hash("a"), Some("t2"), true), Step::Download);
        assert_eq!(decide(&state, hash("b"), Some("t2"), true), Step::Upload);
        assert_eq!(decide(&state, hash("b"), Some("t2"), false), Step::Download);
    }

    #[test]
    fn hash_ignores_line_endings() {
        assert_eq!(hash("a\r\nb"), hash("a\nb"));
        assert_ne!(hash("a"), hash("b"));
        assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-12-17T10:00:00Z"), Some(1_797_501_600));
        assert_eq!(parse_time("2000-03-01T00:00:01Z"), Some(951_868_801));
        assert_eq!(parse_time("nope"), None);
    }
}
