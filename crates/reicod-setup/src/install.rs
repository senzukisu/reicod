//! What installing and removing ReiCod actually does. No UI here.
//!
//! Layout of the install folder:
//! ```text
//! ReiCod\
//!   reicod.exe
//!   uninstall.exe   (a copy of this installer)
//!   data\           (settings, languages, themes: ReiCod keeps them here)
//! ```

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const APP_EXE: &str = "reicod.exe";
pub const UNINSTALL_EXE: &str = "uninstall.exe";
pub const DATA_DIR: &str = "data";
const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\ReiCod";

#[derive(Debug, Clone)]
pub struct Options {
    pub dir: PathBuf,
    pub start_menu: bool,
    pub desktop: bool,
    /// Add/remove programs entry. Off in tests.
    pub register: bool,
    /// Updating: ReiCod is still shutting down, wait for its exe to unlock.
    pub wait_for_exit: bool,
    /// "Open with ReiCod" in the Explorer menu, with this label. Needs `register`.
    pub explorer: Option<String>,
}

/// Whether this copy of the setup program is the installed `uninstall.exe`.
pub fn is_uninstaller(exe: &Path) -> bool {
    exe.file_name()
        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(UNINSTALL_EXE))
}

pub fn default_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
        .join("Programs")
        .join("ReiCod")
}

/// Folder of an existing install, from the uninstall entry.
pub fn installed_dir() -> Option<PathBuf> {
    let out = hidden("reg")
        .args(["query", UNINSTALL_KEY, "/v", "InstallLocation"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    parse_reg_value(&text, "InstallLocation").map(PathBuf::from)
}

fn parse_reg_value(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(name)?;
        let value = rest.trim_start().strip_prefix("REG_SZ")?.trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

fn hidden(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run(command: &mut Command) -> io::Result<()> {
    let output = command.output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}

fn unpack(gz: &[u8], to: &Path) -> io::Result<u64> {
    let mut file = std::fs::File::create(to)?;
    let size = io::copy(&mut flate2::read::GzDecoder::new(gz), &mut file)?;
    file.sync_all()?;
    Ok(size)
}

/// Unpacks the gzipped program. `progress` gets a fraction and what's happening.
pub fn install(
    options: &Options,
    payload: &[u8],
    progress: &dyn Fn(f32, &'static str),
) -> io::Result<PathBuf> {
    if payload.is_empty() {
        return Err(io::Error::other(
            "this installer was built without ReiCod inside",
        ));
    }
    let dir = &options.dir;
    progress(0.05, "folder");
    std::fs::create_dir_all(dir.join(DATA_DIR))?;

    progress(0.15, "files");
    let exe = dir.join(APP_EXE);
    let temp = dir.join("reicod.exe.new");
    let size = unpack(payload, &temp).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })?;
    // the old exe is locked while ReiCod runs; when updating, it is closing
    // right now, so give it a few seconds
    let mut tries = if options.wait_for_exit { 40 } else { 1 };
    loop {
        match std::fs::rename(&temp, &exe) {
            Ok(()) => break,
            Err(_) if tries > 1 => {
                tries -= 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(err) => {
                let _ = std::fs::remove_file(&temp);
                return Err(io::Error::new(
                    err.kind(),
                    "ReiCod is running: close it and try again",
                ));
            }
        }
    }

    progress(0.6, "uninstaller");
    let me = std::env::current_exe()?;
    let uninstaller = dir.join(UNINSTALL_EXE);
    if !same_file(&me, &uninstaller) {
        std::fs::copy(&me, &uninstaller)?;
    }

    if options.start_menu {
        progress(0.7, "shortcuts");
        if let Some(menu) = start_menu_dir() {
            shortcut(&exe, &menu.join("ReiCod.lnk"))?;
        }
    }
    if options.desktop {
        if let Some(desktop) = desktop_dir() {
            shortcut(&exe, &desktop.join("ReiCod.lnk"))?;
        }
    }

    if options.register {
        progress(0.85, "registry");
        register(dir, size)?;
        if let Some(label) = &options.explorer {
            let targets = reicod_explorer::Targets {
                folders: true,
                files: true,
            };
            // a menu item that didn't stick isn't worth failing the install over
            let _ = reicod_explorer::set(&exe, label, targets);
        }
    }
    progress(1.0, "done");
    Ok(exe)
}

/// Removes the program. The folder itself (and this uninstaller, which is
/// running from it) goes a moment after we exit.
pub fn uninstall(dir: &Path, keep_data: bool, register: bool) -> io::Result<()> {
    let exe = dir.join(APP_EXE);
    if exe.exists() {
        std::fs::remove_file(&exe).map_err(|err| {
            io::Error::new(err.kind(), "ReiCod is running: close it and try again")
        })?;
    }
    for link in [
        start_menu_dir().map(|d| d.join("ReiCod.lnk")),
        desktop_dir().map(|d| d.join("ReiCod.lnk")),
    ]
    .into_iter()
    .flatten()
    {
        let _ = std::fs::remove_file(link);
    }
    if !keep_data {
        let _ = std::fs::remove_dir_all(dir.join(DATA_DIR));
    }
    if register {
        let _ = run(hidden("reg").args(["delete", UNINSTALL_KEY, "/f"]));
        let _ = reicod_explorer::remove();
    }

    let me = std::env::current_exe()?;
    let uninstaller = dir.join(UNINSTALL_EXE);
    if same_file(&me, &uninstaller) {
        // can't delete a running exe: let cmd do it once we're gone
        let script = if keep_data {
            format!(
                "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\"",
                uninstaller.display()
            )
        } else {
            format!(
                "ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"",
                dir.display()
            )
        };
        hidden("cmd").args(["/c", &script]).spawn()?;
    } else {
        let _ = std::fs::remove_file(&uninstaller);
        if !keep_data {
            let _ = std::fs::remove_dir(dir);
        }
    }
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn start_menu_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs"))
}

fn desktop_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|d| PathBuf::from(d).join("Desktop"))
}

/// A .lnk through the Windows Script Host, which every Windows has.
fn shortcut(target: &Path, link: &Path) -> io::Result<()> {
    let quote = |p: &Path| p.display().to_string().replace('\'', "''");
    let workdir = target.parent().unwrap_or(target);
    let script = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{}'); \
         $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.IconLocation = '{},0'; \
         $s.Description = 'ReiCod'; $s.Save()",
        quote(link),
        quote(target),
        quote(workdir),
        quote(target),
    );
    run(hidden("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]))
}

fn register(dir: &Path, size: u64) -> io::Result<()> {
    let exe = dir.join(APP_EXE).display().to_string();
    let uninstall = format!("\"{}\" --uninstall", dir.join(UNINSTALL_EXE).display());
    let location = dir.display().to_string();
    let size_kb = (size / 1024).to_string();
    let values: [(&str, &str, &str); 9] = [
        ("DisplayName", "REG_SZ", "ReiCod"),
        ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")),
        ("Publisher", "REG_SZ", "ReiCod"),
        ("DisplayIcon", "REG_SZ", &exe),
        ("InstallLocation", "REG_SZ", &location),
        ("UninstallString", "REG_SZ", &uninstall),
        ("EstimatedSize", "REG_DWORD", &size_kb),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
    ];
    for (name, kind, value) in values {
        run(hidden("reg").args([
            "add",
            UNINSTALL_KEY,
            "/v",
            name,
            "/t",
            kind,
            "/d",
            value,
            "/f",
        ]))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The way build.rs does it.
    fn pack(exe: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        gz.write_all(exe).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn knows_the_uninstaller_by_name() {
        assert!(is_uninstaller(Path::new(r"C:\Games\ReiCod\uninstall.exe")));
        assert!(is_uninstaller(Path::new(r"C:\Games\ReiCod\Uninstall.EXE")));
        assert!(!is_uninstaller(Path::new(
            r"C:\Downloads\ReiCod-Setup-0.3.0.exe"
        )));
        assert!(!is_uninstaller(Path::new(r"C:\Games\ReiCod\reicod.exe")));
    }

    #[test]
    fn installs_and_removes_into_a_folder() {
        let packed = pack(b"MZ fake exe");
        let dir = std::env::temp_dir().join(format!("reicod-setup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let options = Options {
            dir: dir.clone(),
            start_menu: false,
            desktop: false,
            register: false,
            wait_for_exit: false,
            explorer: None,
        };
        let steps = std::cell::RefCell::new(Vec::new());
        let exe = install(&options, &packed, &|f, step| {
            steps.borrow_mut().push((f, step))
        })
        .unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ fake exe");
        assert!(dir.join(DATA_DIR).is_dir());
        assert!(dir.join(UNINSTALL_EXE).is_file());
        assert_eq!(steps.borrow().last(), Some(&(1.0, "done")));

        // reinstall over the top keeps the settings
        std::fs::write(
            dir.join(DATA_DIR).join("settings.toml"),
            "theme = \"light\"",
        )
        .unwrap();
        install(&options, &pack(b"MZ newer"), &|_, _| {}).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ newer");
        assert!(dir.join(DATA_DIR).join("settings.toml").is_file());

        uninstall(&dir, true, false).unwrap();
        assert!(!exe.exists());
        assert!(!dir.join(UNINSTALL_EXE).exists());
        assert!(dir.join(DATA_DIR).join("settings.toml").is_file());

        uninstall(&dir, false, false).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn makes_a_shortcut() {
        let dir = std::env::temp_dir().join(format!("reicod-lnk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("ReiCod.lnk");
        shortcut(&std::env::current_exe().unwrap(), &link).unwrap();
        assert!(link.is_file());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_an_empty_payload() {
        let options = Options {
            dir: std::env::temp_dir().join("reicod-setup-empty"),
            start_menu: false,
            desktop: false,
            register: false,
            wait_for_exit: false,
            explorer: None,
        };
        assert!(install(&options, b"", &|_, _| {}).is_err());
    }

    #[test]
    fn unpacks_and_notices_damage() {
        let exe = b"MZ not really a program".repeat(1000);
        let gz = pack(&exe);
        let to = std::env::temp_dir().join(format!("reicod-unpack-{}", std::process::id()));

        assert_eq!(unpack(&gz, &to).unwrap(), exe.len() as u64);
        assert_eq!(std::fs::read(&to).unwrap(), exe);
        // a damaged download fails instead of installing half a program
        assert!(unpack(&gz[..gz.len() / 2], &to).is_err());
        std::fs::remove_file(to).unwrap();
    }

    #[test]
    fn reads_reg_query_output() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\...\\ReiCod\r\n    InstallLocation    REG_SZ    C:\\Users\\me\\AppData\\Local\\Programs\\ReiCod\r\n\r\n";
        assert_eq!(
            parse_reg_value(out, "InstallLocation").as_deref(),
            Some(r"C:\Users\me\AppData\Local\Programs\ReiCod")
        );
        assert_eq!(parse_reg_value(out, "DisplayName"), None);
    }
}
