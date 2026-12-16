//! The parts of DAP bodies the UI shows. Lines here are 0-based, like the
//! editor's; DAP's are 1-based.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thread {
    pub id: i64,
    pub name: String,
}

impl Thread {
    pub fn list(body: &Value) -> Vec<Thread> {
        array(&body["threads"])
            .map(|t| Thread {
                id: t["id"].as_i64().unwrap_or(0),
                name: str(&t["name"]),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFrame {
    pub id: i64,
    pub name: String,
    /// `None` for frames without source (library code, …).
    pub path: Option<PathBuf>,
    pub line: usize,
}

impl StackFrame {
    pub fn list(body: &Value) -> Vec<StackFrame> {
        array(&body["stackFrames"])
            .map(|f| StackFrame {
                id: f["id"].as_i64().unwrap_or(0),
                name: str(&f["name"]),
                path: f["source"]["path"].as_str().map(PathBuf::from),
                line: (f["line"].as_u64().unwrap_or(1) as usize).saturating_sub(1),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub name: String,
    pub reference: i64,
    /// Slow to read (globals, registers); not opened by default.
    pub expensive: bool,
}

impl Scope {
    pub fn list(body: &Value) -> Vec<Scope> {
        array(&body["scopes"])
            .map(|s| Scope {
                name: str(&s["name"]),
                reference: s["variablesReference"].as_i64().unwrap_or(0),
                expensive: s["expensive"].as_bool().unwrap_or(false),
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: String,
    pub ty: Option<String>,
    /// Non-zero when it has children (a struct, a list, …).
    pub reference: i64,
}

impl Variable {
    pub fn list(body: &Value) -> Vec<Variable> {
        array(&body["variables"])
            .map(|v| Variable {
                name: str(&v["name"]),
                value: str(&v["value"]),
                ty: v["type"]
                    .as_str()
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned),
                reference: v["variablesReference"].as_i64().unwrap_or(0),
            })
            .collect()
    }
}

/// `setBreakpoints` for one file, replacing all of its breakpoints.
pub fn set_breakpoints_args(path: &Path, lines: &[usize]) -> Value {
    json!({
        "source": {
            "path": path.display().to_string(),
            "name": path.file_name().map(|n| n.to_string_lossy().into_owned()),
        },
        "breakpoints": lines.iter().map(|l| json!({"line": l + 1})).collect::<Vec<_>>(),
        "sourceModified": false,
    })
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn str(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bodies() {
        let frames = StackFrame::list(&json!({"stackFrames": [
            {"id": 7, "name": "main", "line": 12, "column": 1, "source": {"path": "/p/main.py"}},
            {"id": 8, "name": "<module>", "line": 1, "column": 1},
        ]}));
        assert_eq!(frames[0].line, 11);
        assert_eq!(frames[0].path.as_deref(), Some(Path::new("/p/main.py")));
        assert_eq!(frames[1].path, None);

        let vars = Variable::list(&json!({"variables": [
            {"name": "x", "value": "3", "type": "int", "variablesReference": 0},
            {"name": "items", "value": "[1, 2]", "type": "", "variablesReference": 5},
        ]}));
        assert_eq!(vars[0].ty.as_deref(), Some("int"));
        assert_eq!(vars[1].ty, None);
        assert_eq!(vars[1].reference, 5);

        assert_eq!(
            Thread::list(&json!({"threads": [{"id": 1, "name": "Main"}]}))[0].name,
            "Main"
        );
        assert!(Scope::list(&json!({})).is_empty());
    }

    #[test]
    fn breakpoint_lines_are_one_based() {
        let args = set_breakpoints_args(Path::new("/p/a.py"), &[0, 9]);
        assert_eq!(args["breakpoints"], json!([{"line": 1}, {"line": 10}]));
        assert_eq!(args["source"]["name"], "a.py");
    }
}
