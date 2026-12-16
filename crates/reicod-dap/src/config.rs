//! What to debug and with which adapter: `.reicod/debug.toml` in the project,
//! or a guess from the open file when there's none.
//!
//! ```toml
//! [[configuration]]
//! name = "Server"
//! adapter = "python"       # python | lldb | go
//! program = "app/main.py"
//! args = ["--port", "8000"]
//! cwd = "."
//! env = { DEBUG = "1" }
//! stop_on_entry = false
//! build = ["cargo", "build"]   # run first, optional
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::client::AdapterCommand;
use crate::which;

pub const CONFIG_FILE: &str = ".reicod/debug.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdapterKind {
    /// debugpy
    Python,
    /// lldb-dap from LLVM: Rust, C, C++, Swift, Zig
    Lldb,
    /// Delve
    Go,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Config {
    pub name: String,
    pub adapter: AdapterKind,
    /// Relative to the project root.
    pub program: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub stop_on_entry: bool,
    /// A command to run before starting, like `cargo build`.
    pub build: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    configuration: Vec<Config>,
}

/// The configurations in `.reicod/debug.toml`; none if the file is missing.
pub fn load(root: &Path) -> Result<Vec<Config>, String> {
    let path = root.join(CONFIG_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(format!("{}: {err}", path.display())),
    };
    toml::from_str::<File>(&text)
        .map(|f| f.configuration)
        .map_err(|err| format!("{CONFIG_FILE}: {err}"))
}

/// A configuration for the open file, when it's clear what to run.
pub fn infer(file: &Path, root: &Path) -> Option<Config> {
    let ext = file.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "py" => Some(Config {
            name: file.file_name()?.to_string_lossy().into_owned(),
            adapter: AdapterKind::Python,
            program: file.strip_prefix(root).unwrap_or(file).to_path_buf(),
            args: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
            stop_on_entry: false,
            build: None,
        }),
        "rs" => {
            let package = cargo_package(root)?;
            let exe = if cfg!(windows) {
                format!("{package}.exe")
            } else {
                package.clone()
            };
            Some(Config {
                name: format!("cargo run ({package})"),
                adapter: AdapterKind::Lldb,
                program: Path::new("target").join("debug").join(exe),
                args: Vec::new(),
                cwd: None,
                env: BTreeMap::new(),
                stop_on_entry: false,
                build: Some(vec!["cargo".into(), "build".into()]),
            })
        }
        "go" => {
            let dir = file.parent()?;
            Some(Config {
                name: "go run".into(),
                adapter: AdapterKind::Go,
                program: dir.strip_prefix(root).unwrap_or(dir).to_path_buf(),
                args: Vec::new(),
                cwd: None,
                env: BTreeMap::new(),
                stop_on_entry: false,
                build: None,
            })
        }
        _ => None,
    }
}

/// `[package] name` of the Cargo.toml in `root`, or its first `[[bin]]`.
fn cargo_package(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let manifest: toml::Value = toml::from_str(&text).ok()?;
    manifest
        .get("bin")
        .and_then(|b| b.as_array())
        .and_then(|b| b.first())
        .and_then(|b| b.get("name"))
        .or_else(|| manifest.get("package")?.get("name"))
        .and_then(|n| n.as_str())
        .map(str::to_owned)
}

impl AdapterKind {
    pub fn name(self) -> &'static str {
        match self {
            AdapterKind::Python => "debugpy",
            AdapterKind::Lldb => "lldb-dap",
            AdapterKind::Go => "Delve",
        }
    }

    /// How to install it, shown when it isn't found.
    pub fn install_hint(self) -> &'static str {
        match self {
            AdapterKind::Python => "pip install debugpy",
            AdapterKind::Lldb => {
                "LLVM (lldb-dap) from https://github.com/llvm/llvm-project/releases"
            }
            AdapterKind::Go => "go install github.com/go-delve/delve/cmd/dlv@latest",
        }
    }

    /// Finds the adapter on this machine. For debugpy this only finds Python;
    /// whether debugpy is installed shows when the adapter starts.
    pub fn command(self) -> Option<AdapterCommand> {
        match self {
            AdapterKind::Python => {
                let python = ["python", "python3", "py"].into_iter().find_map(which)?;
                Some(AdapterCommand {
                    program: python,
                    args: vec!["-m".into(), "debugpy.adapter".into()],
                    tcp: false,
                })
            }
            AdapterKind::Lldb => {
                let program = ["lldb-dap", "lldb-vscode"].into_iter().find_map(which)?;
                Some(AdapterCommand {
                    program,
                    args: Vec::new(),
                    tcp: false,
                })
            }
            AdapterKind::Go => Some(AdapterCommand {
                program: which("dlv")?,
                args: vec!["dap".into(), "--listen".into(), "127.0.0.1:{port}".into()],
                tcp: true,
            }),
        }
    }

    /// `adapterID` for `initialize`.
    pub fn id(self) -> &'static str {
        match self {
            AdapterKind::Python => "debugpy",
            AdapterKind::Lldb => "lldb-dap",
            AdapterKind::Go => "go",
        }
    }
}

impl Config {
    pub fn cwd(&self, root: &Path) -> PathBuf {
        match &self.cwd {
            Some(cwd) => root.join(cwd),
            None => root.to_path_buf(),
        }
    }

    /// Arguments of the `launch` request.
    pub fn launch_args(&self, root: &Path) -> Value {
        let program = root.join(&self.program).display().to_string();
        let cwd = self.cwd(root).display().to_string();
        match self.adapter {
            AdapterKind::Python => json!({
                "type": "python",
                "request": "launch",
                "name": self.name,
                "program": program,
                "args": self.args,
                "cwd": cwd,
                "env": self.env,
                "stopOnEntry": self.stop_on_entry,
                "console": "internalConsole",
                "redirectOutput": true,
                "justMyCode": true,
            }),
            AdapterKind::Lldb => json!({
                "name": self.name,
                "program": program,
                "args": self.args,
                "cwd": cwd,
                "env": self.env.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>(),
                "stopOnEntry": self.stop_on_entry,
            }),
            AdapterKind::Go => json!({
                "name": self.name,
                "mode": "debug",
                "program": program,
                "args": self.args,
                "cwd": cwd,
                "env": self.env,
                "stopOnEntry": self.stop_on_entry,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reicod-dap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".reicod")).unwrap();
        dir
    }

    #[test]
    fn reads_debug_toml() {
        let root = temp("load");
        assert!(load(&root).unwrap().is_empty());
        std::fs::write(
            root.join(CONFIG_FILE),
            r#"
[[configuration]]
name = "Server"
adapter = "python"
program = "app/main.py"
args = ["--port", "8000"]
env = { DEBUG = "1" }

[[configuration]]
name = "Native"
adapter = "lldb"
program = "build/app"
build = ["make"]
"#,
        )
        .unwrap();
        let configs = load(&root).unwrap();
        assert_eq!(configs.len(), 2);
        assert_eq!(configs[0].adapter, AdapterKind::Python);
        assert_eq!(configs[1].build.as_deref(), Some(&["make".to_owned()][..]));

        let launch = configs[0].launch_args(&root);
        assert_eq!(launch["args"], json!(["--port", "8000"]));
        assert_eq!(launch["env"]["DEBUG"], "1");
        assert!(launch["program"].as_str().unwrap().ends_with("main.py"));
        assert_eq!(configs[1].launch_args(&root)["env"], json!([]));

        std::fs::write(root.join(CONFIG_FILE), "[[configuration]]\nname = 1").unwrap();
        assert!(load(&root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn guesses_from_the_file() {
        let root = temp("infer");
        let py = infer(&root.join("tools").join("run.py"), &root).unwrap();
        assert_eq!(py.adapter, AdapterKind::Python);
        assert_eq!(py.program, Path::new("tools").join("run.py"));

        // Rust needs a Cargo.toml to know the binary
        assert!(infer(&root.join("src").join("main.rs"), &root).is_none());
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"hello\"\n").unwrap();
        let rs = infer(&root.join("src").join("main.rs"), &root).unwrap();
        assert_eq!(rs.adapter, AdapterKind::Lldb);
        assert!(rs
            .program
            .ends_with(if cfg!(windows) { "hello.exe" } else { "hello" }));
        assert!(rs.build.is_some());

        assert!(infer(&root.join("notes.md"), &root).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
