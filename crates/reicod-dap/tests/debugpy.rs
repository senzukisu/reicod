//! A whole session against the real debugpy, the same steps the debug panel
//! takes. Needs Python with debugpy, so it only runs when asked:
//! `cargo test -p reicod-dap --test debugpy -- --ignored`

use std::path::PathBuf;
use std::time::Duration;

use async_channel::Receiver;
use reicod_dap::{
    infer, set_breakpoints_args, AdapterKind, Client, Incoming, Scope, StackFrame, Variable,
};
use serde_json::{json, Value};

const SCRIPT: &str = "\
def add(a, b):
    total = a + b
    return total

x = 40
y = add(x, 2)
print('result', y)
";

fn wait_event(incoming: &Receiver<Incoming>, name: &str, output: &mut String) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        assert!(
            std::time::Instant::now() < deadline,
            "no {name} event in 30 s"
        );
        match incoming.recv_blocking().expect("adapter still there") {
            Incoming::Event(e) if e.event == name => return e.body,
            Incoming::Event(e) if e.event == "output" => {
                output.push_str(e.body["output"].as_str().unwrap_or_default())
            }
            Incoming::Closed => panic!("adapter closed while waiting for {name}"),
            _ => {}
        }
    }
}

fn ok(client: &Client, command: &str, args: Value) -> Value {
    client
        .request(command, args)
        .recv_blocking()
        .unwrap()
        .into_result()
        .unwrap_or_else(|err| panic!("{command}: {err}"))
}

#[test]
#[ignore]
fn breakpoint_variables_step_and_exit() {
    let root: PathBuf = std::env::temp_dir().join(format!("reicod-debugpy-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let script = root.join("main.py");
    std::fs::write(&script, SCRIPT).unwrap();

    let config = infer(&script, &root).expect("a .py file is runnable");
    assert_eq!(config.adapter, AdapterKind::Python);
    let command = config.adapter.command().expect("Python on PATH");
    let (client, incoming) = Client::spawn(&command, &root).expect("debugpy starts");

    let caps = ok(
        &client,
        "initialize",
        json!({"clientID": "reicod", "adapterID": "debugpy", "pathFormat": "path",
               "linesStartAt1": true, "columnsStartAt1": true}),
    );
    assert_eq!(caps["supportsConfigurationDoneRequest"], true);

    // launch answers only after configurationDone
    let launch = client.request("launch", config.launch_args(&root));
    let mut output = String::new();
    wait_event(&incoming, "initialized", &mut output);

    // line 2 (0-based 1): `total = a + b`
    let set = ok(
        &client,
        "setBreakpoints",
        set_breakpoints_args(&script, &[1]),
    );
    assert_eq!(set["breakpoints"][0]["verified"], true, "{set}");
    ok(&client, "configurationDone", Value::Null);
    launch
        .recv_blocking()
        .unwrap()
        .into_result()
        .expect("launch");

    let stopped = wait_event(&incoming, "stopped", &mut output);
    assert_eq!(stopped["reason"], "breakpoint");
    let thread = stopped["threadId"].as_i64().unwrap();

    let frames = StackFrame::list(&ok(
        &client,
        "stackTrace",
        json!({"threadId": thread, "startFrame": 0, "levels": 20}),
    ));
    assert_eq!(frames[0].name, "add");
    assert_eq!(frames[0].line, 1);
    assert_eq!(
        frames[0]
            .path
            .as_deref()
            .map(|p| p.file_name().unwrap().to_owned()),
        Some("main.py".into())
    );

    let scopes = Scope::list(&ok(&client, "scopes", json!({"frameId": frames[0].id})));
    let locals = scopes.iter().find(|s| !s.expensive).expect("locals");
    let vars = Variable::list(&ok(
        &client,
        "variables",
        json!({"variablesReference": locals.reference}),
    ));
    let value = |name: &str| {
        vars.iter()
            .find(|v| v.name == name)
            .map(|v| v.value.clone())
    };
    assert_eq!(value("a").as_deref(), Some("40"));
    assert_eq!(value("b").as_deref(), Some("2"));

    // step over the addition: total appears
    ok(&client, "next", json!({"threadId": thread}));
    let stepped = wait_event(&incoming, "stopped", &mut output);
    assert_eq!(stepped["reason"], "step");
    let frames = StackFrame::list(&ok(
        &client,
        "stackTrace",
        json!({"threadId": thread, "startFrame": 0, "levels": 20}),
    ));
    assert_eq!(frames[0].line, 2);
    let scopes = Scope::list(&ok(&client, "scopes", json!({"frameId": frames[0].id})));
    let vars = Variable::list(&ok(
        &client,
        "variables",
        json!({"variablesReference": scopes[0].reference}),
    ));
    assert!(
        vars.iter().any(|v| v.name == "total" && v.value == "42"),
        "{vars:?}"
    );

    ok(&client, "continue", json!({"threadId": thread}));
    wait_event(&incoming, "terminated", &mut output);
    assert!(output.contains("result 42"), "program output: {output:?}");

    drop(client);
    let _ = std::fs::remove_dir_all(&root);
}
