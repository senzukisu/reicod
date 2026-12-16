//! Updates: the latest GitHub release and downloading its installer.

use std::io::{Read, Write};
use std::path::Path;

use serde::Deserialize;

use crate::{agent, Error};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

impl Release {
    /// "v0.3.0" → "0.3.0".
    pub fn version(&self) -> &str {
        self.tag_name.trim_start_matches('v')
    }

    /// The Windows installer attached to the release.
    pub fn installer(&self) -> Option<&Asset> {
        self.assets.iter().find(|a| {
            let name = a.name.to_lowercase();
            name.starts_with("reicod-setup") && name.ends_with(".exe")
        })
    }
}

/// Latest published (non-draft, non-prerelease) release of `owner/repo`.
pub fn latest_release(repo: &str) -> Result<Release, Error> {
    let release = agent()
        .get(&format!(
            "https://api.github.com/repos/{repo}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .read_json::<Release>()?;
    Ok(release)
}

/// Whether `candidate` is a newer version than `current` ("0.3.0" > "0.2.2").
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.trim_start_matches('v')
            .split(['.', '-', '+'])
            .take(3)
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    }
    let (a, b) = (parts(candidate), parts(current));
    for i in 0..3 {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

/// Downloads `url` to `dest`, calling `progress(received, total)` as it goes.
/// Writes to a `.part` file first, so a broken download never looks finished.
pub fn download(
    url: &str,
    dest: &Path,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<(), Error> {
    let mut response = agent().get(url).call()?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
    copy_with_progress(&mut reader, dest, total, progress)
}

fn copy_with_progress(
    reader: &mut dyn Read,
    dest: &Path,
    total: Option<u64>,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<(), Error> {
    let part = dest.with_extension("part");
    let io = |err: std::io::Error| Error(err.to_string());
    let mut file = std::fs::File::create(&part).map_err(io)?;
    let mut buf = vec![0; 64 * 1024];
    let mut received = 0u64;
    progress(0, total);
    loop {
        let n = reader.read(&mut buf).map_err(io)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(io)?;
        received += n as u64;
        progress(received, total);
    }
    file.flush().map_err(io)?;
    drop(file);
    if total.is_some_and(|t| t != received) {
        let _ = std::fs::remove_file(&part);
        return Err(Error("the download was cut short".into()));
    }
    std::fs::rename(&part, dest).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.3.0", "0.2.2"));
        assert!(is_newer("v0.2.3", "0.2.2"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.2", "0.2.2"));
        assert!(!is_newer("0.2.0", "0.2.2"));
        assert!(!is_newer("garbage", "0.2.2"));
    }

    #[test]
    fn finds_the_installer() {
        let release: Release = serde_json::from_str(
            r#"{"tag_name":"v0.3.0","html_url":"https://x","assets":[
                {"name":"ReiCod-0.3.0-portable.zip","size":1,"browser_download_url":"https://a"},
                {"name":"ReiCod-Setup-0.3.0.exe","size":2,"browser_download_url":"https://b"}]}"#,
        )
        .unwrap();
        assert_eq!(release.version(), "0.3.0");
        assert_eq!(
            release.installer().unwrap().browser_download_url,
            "https://b"
        );
    }

    #[test]
    fn copies_with_progress() {
        let dir = std::env::temp_dir().join(format!("reicod-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("setup.exe");
        let data = vec![7u8; 200_000];
        let mut seen = Vec::new();
        copy_with_progress(&mut data.as_slice(), &dest, Some(200_000), &mut |r, t| {
            seen.push((r, t))
        })
        .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap().len(), 200_000);
        assert_eq!(seen.last(), Some(&(200_000, Some(200_000))));
        assert!(seen.len() > 2);

        // a short body is an error and leaves nothing behind
        let short = vec![1u8; 10];
        assert!(copy_with_progress(
            &mut short.as_slice(),
            &dest.with_file_name("x.exe"),
            Some(99),
            &mut |_, _| {}
        )
        .is_err());
        assert!(!dir.join("x.exe").exists() && !dir.join("x.part").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
