//! "Open with ReiCod" in the Explorer right-click menu: on folders, on the
//! empty space inside a folder, and on files. Per user (HKCU), so no admin
//! rights are needed, and it goes away with the uninstaller.
//!
//! On Windows 11 these items sit under "Show more options"; the short menu
//! only takes apps packaged as MSIX.

use std::io;
use std::path::Path;
use std::process::Command;

const CLASSES: &str = r"HKCU\Software\Classes";
const VERB: &str = "ReiCod";

/// Where the menu item shows up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Targets {
    /// A folder, and the empty space inside one.
    pub folders: bool,
    /// Any file.
    pub files: bool,
}

/// One registry key under `HKCU\Software\Classes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// e.g. `Directory\shell\ReiCod`
    pub key: String,
    pub label: String,
    pub icon: String,
    /// The command line, with `%V` (folder) or `%1` (file).
    pub command: String,
}

/// The keys that make up the menu for `targets`.
pub fn entries(exe: &Path, label: &str, targets: Targets) -> Vec<Entry> {
    let exe = exe.display().to_string();
    let entry = |class: &str, arg: &str| Entry {
        key: format!(r"{class}\shell\{VERB}"),
        label: label.to_owned(),
        icon: format!("\"{exe}\",0"),
        command: format!("\"{exe}\" \"{arg}\""),
    };
    let mut out = Vec::new();
    if targets.folders {
        out.push(entry("Directory", "%V"));
        out.push(entry(r"Directory\Background", "%V"));
    }
    if targets.files {
        out.push(entry("*", "%1"));
    }
    out
}

/// Every key we might have written, for removal and for checking.
fn all_keys() -> [(String, bool); 3] {
    [
        (format!(r"Directory\shell\{VERB}"), true),
        (format!(r"Directory\Background\shell\{VERB}"), true),
        (format!(r"*\shell\{VERB}"), false),
    ]
}

/// Writes the menu for `targets` and removes the rest.
pub fn set(exe: &Path, label: &str, targets: Targets) -> io::Result<()> {
    remove()?;
    for entry in entries(exe, label, targets) {
        let key = format!(r"{CLASSES}\{}", entry.key);
        reg(&["add", &key, "/ve", "/d", &entry.label, "/f"])?;
        reg(&["add", &key, "/v", "Icon", "/d", &entry.icon, "/f"])?;
        reg(&[
            "add",
            &format!(r"{key}\command"),
            "/ve",
            "/d",
            &entry.command,
            "/f",
        ])?;
    }
    Ok(())
}

/// Takes the menu item away everywhere. Missing keys are fine.
pub fn remove() -> io::Result<()> {
    for (key, _) in all_keys() {
        let key = format!(r"{CLASSES}\{key}");
        if exists(&key) {
            reg(&["delete", &key, "/f"])?;
        }
    }
    Ok(())
}

/// What's in the menu right now.
pub fn current() -> Targets {
    let mut targets = Targets::default();
    for (key, folder) in all_keys() {
        if exists(&format!(r"{CLASSES}\{key}")) {
            if folder {
                targets.folders = true;
            } else {
                targets.files = true;
            }
        }
    }
    targets
}

fn exists(key: &str) -> bool {
    cfg!(windows) && reg(&["query", key]).is_ok()
}

fn reg(args: &[&str]) -> io::Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    let mut command = Command::new("reg");
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}

/// The menu item's text in the interface language: "ru", "uk", anything else is English.
pub fn label(lang: &str) -> &'static str {
    match lang {
        "ru" => "Открыть с помощью ReiCod",
        "uk" => "Відкрити за допомогою ReiCod",
        _ => "Open with ReiCod",
    }
}

/// Renames the menu items that are there, so they follow the interface language.
pub fn relabel(label: &str) -> io::Result<()> {
    for (key, _) in all_keys() {
        let key = format!(r"{CLASSES}\{key}");
        if exists(&key) {
            reg(&["add", &key, "/ve", "/d", label, "/f"])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_the_language() {
        assert_eq!(label("ru"), "Открыть с помощью ReiCod");
        assert_eq!(label("uk"), "Відкрити за допомогою ReiCod");
        assert_eq!(label("en"), "Open with ReiCod");
    }

    #[test]
    fn builds_the_keys() {
        let exe = Path::new(r"C:\Apps\ReiCod\reicod.exe");
        let all = entries(
            exe,
            "Open with ReiCod",
            Targets {
                folders: true,
                files: true,
            },
        );
        let keys: Vec<_> = all.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                r"Directory\shell\ReiCod",
                r"Directory\Background\shell\ReiCod",
                r"*\shell\ReiCod"
            ]
        );
        assert_eq!(all[0].command, r#""C:\Apps\ReiCod\reicod.exe" "%V""#);
        assert_eq!(all[2].command, r#""C:\Apps\ReiCod\reicod.exe" "%1""#);
        assert_eq!(all[0].icon, r#""C:\Apps\ReiCod\reicod.exe",0"#);

        let folders = entries(
            exe,
            "x",
            Targets {
                folders: true,
                files: false,
            },
        );
        assert_eq!(folders.len(), 2);
        assert!(entries(exe, "x", Targets::default()).is_empty());
    }

    /// Writes to the real registry, so it only runs when asked:
    /// `cargo test -p reicod-explorer -- --ignored`
    #[test]
    #[ignore]
    fn round_trip_in_the_registry() {
        let exe = std::env::current_exe().unwrap();
        let before = current();
        set(
            &exe,
            "ReiCod test",
            Targets {
                folders: true,
                files: false,
            },
        )
        .unwrap();
        assert_eq!(
            current(),
            Targets {
                folders: true,
                files: false
            }
        );
        remove().unwrap();
        assert_eq!(current(), Targets::default());
        // put back whatever was there
        if before != Targets::default() {
            set(&exe, label("ru"), before).unwrap();
        }
    }
}
