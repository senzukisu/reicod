//! The debugger: breakpoints (shared with every editor), and the bottom panel
//! that runs one debug session through `reicod-dap`: start, step, the call
//! stack, variables and the program's output.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_channel::Receiver;
use gpui::{
    div, prelude::*, px, App, Context, ElementId, EventEmitter, Global, ScrollHandle, SharedString,
    Subscription, Task, Window,
};
use reicod_dap::{
    infer, load, set_breakpoints_args, Client, Config, Incoming, Scope, StackFrame, Variable,
};
use reicod_ui::theme;
use serde_json::{json, Value};

use crate::i18n::t;
use crate::tooltip::Tooltip;

pub const DEFAULT_HEIGHT: f32 = 260.;
const MAX_OUTPUT: usize = 5000;

/// Breakpoints, and where the program is stopped. Editors paint both.
#[derive(Default)]
pub struct DebugState {
    /// 0-based lines.
    pub breakpoints: BTreeMap<PathBuf, BTreeSet<usize>>,
    pub stopped: Option<(PathBuf, usize)>,
}

impl Global for DebugState {}

pub fn init(cx: &mut App) {
    cx.set_global(DebugState::default());
}

pub fn toggle_breakpoint(path: PathBuf, line: usize, cx: &mut App) {
    cx.update_global::<DebugState, _>(|state, _| {
        let lines = state.breakpoints.entry(path.clone()).or_default();
        if !lines.remove(&line) {
            lines.insert(line);
        }
        if lines.is_empty() {
            state.breakpoints.remove(&path);
        }
    });
}

pub fn breakpoints(path: &Path, cx: &App) -> Vec<usize> {
    cx.try_global::<DebugState>()
        .and_then(|s| s.breakpoints.get(path))
        .map(|l| l.iter().copied().collect())
        .unwrap_or_default()
}

pub fn stopped_line(path: &Path, cx: &App) -> Option<usize> {
    let (stopped, line) = cx.try_global::<DebugState>()?.stopped.as_ref()?;
    (stopped == path).then_some(*line)
}

fn set_stopped(at: Option<(PathBuf, usize)>, cx: &mut App) {
    cx.update_global::<DebugState, _>(|state, _| state.stopped = at);
}

pub enum DebugPanelEvent {
    /// Show this line: the program stopped there, or a frame was picked.
    Show(PathBuf, usize),
}

impl EventEmitter<DebugPanelEvent> for DebugPanel {}

#[derive(Clone, PartialEq)]
enum Status {
    Idle,
    Starting,
    Running,
    Stopped(String),
    Ended(String),
}

struct Session {
    client: Arc<Client>,
    config: Config,
    thread: Option<i64>,
    frames: Vec<StackFrame>,
    frame: usize,
    scopes: Vec<(Scope, Vec<Variable>)>,
    /// Children of expanded variables, by reference.
    children: HashMap<i64, Vec<Variable>>,
    expanded: HashSet<i64>,
    /// Files we've sent breakpoints for, so removing the last one is sent too.
    sent: BTreeSet<PathBuf>,
    configured: bool,
}

pub struct DebugPanel {
    session: Option<Session>,
    status: Status,
    output: Vec<SharedString>,
    output_scroll: ScrollHandle,
    _run: Option<Task<()>>,
    _events: Option<Task<()>>,
    _breakpoints: Subscription,
}

impl DebugPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let breakpoints = cx.observe_global::<DebugState>(|this, cx| {
            this.send_breakpoints(cx);
            cx.notify();
        });
        Self {
            session: None,
            status: Status::Idle,
            output: Vec::new(),
            output_scroll: ScrollHandle::new(),
            _run: None,
            _events: None,
            _breakpoints: breakpoints,
        }
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    pub fn is_stopped(&self) -> bool {
        matches!(self.status, Status::Stopped(_))
    }

    fn print(&mut self, text: &str) {
        for line in text.trim_end_matches('\n').split('\n') {
            self.output
                .push(line.trim_end_matches('\r').to_owned().into());
        }
        if self.output.len() > MAX_OUTPUT {
            self.output.drain(..self.output.len() - MAX_OUTPUT);
        }
        self.output_scroll.scroll_to_bottom();
    }

    /// Starts debugging: `.reicod/debug.toml` if the project has one,
    /// otherwise a guess from `file`.
    pub fn start(&mut self, root: PathBuf, file: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.session.is_some() || self.status == Status::Starting {
            return;
        }
        self.output.clear();
        let config = match load(&root) {
            Ok(configs) if !configs.is_empty() => Some(configs[0].clone()),
            Ok(_) => file.as_deref().and_then(|f| infer(f, &root)),
            Err(err) => return self.end(err, cx),
        };
        let Some(config) = config else {
            return self.end(
                t(
                    "Нечего запускать: откройте .py, .rs или .go либо опишите запуск в .reicod/debug.toml.",
                    "Nothing to run: open a .py, .rs or .go file, or describe it in .reicod/debug.toml.",
                )
                .to_owned(),
                cx,
            );
        };
        let Some(command) = config.adapter.command() else {
            return self.end(
                crate::tr!(
                    "Не найден отладчик {}. Установите: {}",
                    "{} isn't installed. Get it: {}",
                    "Не знайдено налагоджувач {}. Установіть: {}",
                    config.adapter.name(),
                    config.adapter.install_hint()
                ),
                cx,
            );
        };
        self.status = Status::Starting;
        self.print(&crate::tr!(
            "▶ {} ({})",
            "▶ {} ({})",
            "▶ {} ({})",
            config.name,
            config.adapter.name()
        ));
        cx.notify();

        let cwd = config.cwd(&root);
        self._run = Some(cx.spawn(async move |this, cx| {
            if let Some(build) = config.build.clone().filter(|b| !b.is_empty()) {
                let _ = this.update(cx, |this, cx| {
                    this.print(&format!("$ {}", build.join(" ")));
                    cx.notify();
                });
                let dir = cwd.clone();
                let built = cx
                    .background_spawn(async move { run_build(&build, &dir) })
                    .await;
                let ok = this.update(cx, |this, cx| match built {
                    Ok(text) => {
                        this.print(&text);
                        true
                    }
                    Err(text) => {
                        this.print(&text);
                        this.end(t("Сборка не удалась", "The build failed").to_owned(), cx);
                        false
                    }
                });
                if !matches!(ok, Ok(true)) {
                    return;
                }
            }

            let dir = cwd.clone();
            let spawned = cx
                .background_spawn(async move { Client::spawn(&command, &dir) })
                .await;
            let (client, incoming) = match spawned {
                Ok(pair) => pair,
                Err(err) => {
                    let _ = this.update(cx, |this, cx| this.end(err.to_string(), cx));
                    return;
                }
            };
            let client = Arc::new(client);
            let kind = config.adapter;
            let launch = config.launch_args(&root);
            let _ = this.update(cx, |this, cx| {
                this.session = Some(Session {
                    client: client.clone(),
                    config,
                    thread: None,
                    frames: Vec::new(),
                    frame: 0,
                    scopes: Vec::new(),
                    children: HashMap::new(),
                    expanded: HashSet::new(),
                    sent: BTreeSet::new(),
                    configured: false,
                });
                this.listen(incoming, cx);
            });

            let init = client
                .request(
                    "initialize",
                    json!({
                        "clientID": "reicod",
                        "clientName": "ReiCod",
                        "adapterID": kind.id(),
                        "pathFormat": "path",
                        "linesStartAt1": true,
                        "columnsStartAt1": true,
                        "supportsVariableType": true,
                        "supportsRunInTerminalRequest": false,
                        "locale": match crate::i18n::lang() {
                            crate::i18n::Lang::Ru => "ru",
                            crate::i18n::Lang::Uk => "uk",
                            crate::i18n::Lang::En => "en",
                        },
                    }),
                )
                .recv()
                .await;
            if let Err(err) = init
                .map_err(|e| e.to_string())
                .and_then(|r| r.into_result())
            {
                let _ = this.update(cx, |this, cx| this.end(err, cx));
                return;
            }
            // the answer to `launch` comes after `configurationDone`,
            // which goes out when the adapter says `initialized`
            let launched = client.request("launch", launch).recv().await;
            if let Err(err) = launched
                .map_err(|e| e.to_string())
                .and_then(|r| r.into_result())
            {
                let _ = this.update(cx, |this, cx| this.end(err, cx));
                return;
            }
            let _ = this.update(cx, |this, cx| {
                if this.status == Status::Starting {
                    this.status = Status::Running;
                    cx.notify();
                }
            });
        }));
    }

    fn listen(&mut self, incoming: Receiver<Incoming>, cx: &mut Context<Self>) {
        self._events = Some(cx.spawn(async move |this, cx| {
            while let Ok(message) = incoming.recv().await {
                let closed = matches!(message, Incoming::Closed);
                if this
                    .update(cx, |this, cx| this.handle(message, cx))
                    .is_err()
                    || closed
                {
                    break;
                }
            }
        }));
    }

    fn handle(&mut self, message: Incoming, cx: &mut Context<Self>) {
        match message {
            Incoming::Event(event) => match event.event.as_str() {
                "initialized" => {
                    if let Some(session) = &mut self.session {
                        session.configured = true;
                    }
                    self.send_breakpoints(cx);
                    if let Some(session) = &self.session {
                        drop(session.client.request("configurationDone", Value::Null));
                    }
                }
                "stopped" => {
                    let reason = event.body["description"]
                        .as_str()
                        .or(event.body["reason"].as_str())
                        .unwrap_or("paused")
                        .to_owned();
                    let thread = event.body["threadId"].as_i64();
                    if let Some(session) = &mut self.session {
                        session.thread = thread.or(session.thread);
                    }
                    self.status = Status::Stopped(reason);
                    self.load_stack(cx);
                }
                "continued" => self.resumed(cx),
                "output" => {
                    let category = event.body["category"].as_str().unwrap_or("console");
                    if category != "telemetry" {
                        if let Some(text) = event.body["output"].as_str() {
                            self.print(text);
                        }
                    }
                }
                "exited" => {
                    let code = event.body["exitCode"].as_i64().unwrap_or(0);
                    self.print(&crate::tr!(
                        "Программа завершилась с кодом {code}",
                        "The program exited with code {code}",
                        "Програма завершилася з кодом {code}"
                    ));
                }
                "terminated" => self.end(t("Отладка закончена", "Debugging ended").to_owned(), cx),
                _ => {}
            },
            Incoming::Request { seq, command, .. } => {
                // runInTerminal and friends: the program runs in the adapter instead
                if let Some(session) = &self.session {
                    session.client.respond(seq, &command, false, Value::Null);
                }
            }
            Incoming::Stderr(line) => self.print(&line),
            Incoming::Closed => {
                if self.session.is_some() {
                    self.end(
                        t("Отладчик закрылся", "The debug adapter closed").to_owned(),
                        cx,
                    );
                }
            }
        }
        cx.notify();
    }

    /// Sends every file's breakpoints, including files that just lost their last one.
    fn send_breakpoints(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut().filter(|s| s.configured) else {
            return;
        };
        let all = cx.global::<DebugState>().breakpoints.clone();
        let files: BTreeSet<PathBuf> = all
            .keys()
            .cloned()
            .chain(session.sent.iter().cloned())
            .collect();
        for path in files {
            let lines: Vec<usize> = all
                .get(&path)
                .map(|l| l.iter().copied().collect())
                .unwrap_or_default();
            drop(
                session
                    .client
                    .request("setBreakpoints", set_breakpoints_args(&path, &lines)),
            );
        }
        session.sent = all.keys().cloned().collect();
    }

    fn load_stack(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let Some(thread) = session.thread else { return };
        let reply = session.client.request(
            "stackTrace",
            json!({"threadId": thread, "startFrame": 0, "levels": 64}),
        );
        cx.spawn(async move |this, cx| {
            let Ok(Ok(body)) = reply.recv().await.map(|r| r.into_result()) else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(session) = &mut this.session {
                    session.frames = StackFrame::list(&body);
                    // the first frame with source is where the user is
                    let frame = session
                        .frames
                        .iter()
                        .position(|f| f.path.is_some())
                        .unwrap_or(0);
                    this.select_frame(frame, cx);
                }
            });
        })
        .detach();
    }

    fn select_frame(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(session) = &mut self.session else {
            return;
        };
        let Some(frame) = session.frames.get(ix).cloned() else {
            return;
        };
        session.frame = ix;
        session.scopes.clear();
        session.children.clear();
        if let Some(path) = frame.path.clone() {
            set_stopped(Some((path.clone(), frame.line)), cx);
            cx.emit(DebugPanelEvent::Show(path, frame.line));
        }
        let client = session.client.clone();
        let reply = client.request("scopes", json!({"frameId": frame.id}));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(body)) = reply.recv().await.map(|r| r.into_result()) else {
                return;
            };
            let scopes = Scope::list(&body);
            let mut filled = Vec::new();
            for scope in scopes {
                let variables = if scope.expensive || scope.reference == 0 {
                    Vec::new()
                } else {
                    match client
                        .request("variables", json!({"variablesReference": scope.reference}))
                        .recv()
                        .await
                        .map(|r| r.into_result())
                    {
                        Ok(Ok(body)) => Variable::list(&body),
                        _ => Vec::new(),
                    }
                };
                filled.push((scope, variables));
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(session) = &mut this.session {
                    session.scopes = filled;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_variable(&mut self, reference: i64, cx: &mut Context<Self>) {
        let Some(session) = &mut self.session else {
            return;
        };
        if !session.expanded.remove(&reference) {
            session.expanded.insert(reference);
            if !session.children.contains_key(&reference) {
                let reply = session
                    .client
                    .request("variables", json!({"variablesReference": reference}));
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(body)) = reply.recv().await.map(|r| r.into_result()) else {
                        return;
                    };
                    let _ = this.update(cx, |this, cx| {
                        if let Some(session) = &mut this.session {
                            session.children.insert(reference, Variable::list(&body));
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn resumed(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = &mut self.session {
            session.frames.clear();
            session.scopes.clear();
            session.children.clear();
        }
        self.status = Status::Running;
        set_stopped(None, cx);
        cx.notify();
    }

    /// `continue`, `next`, `stepIn`, `stepOut` or `pause` on the current thread.
    pub fn command(&mut self, command: &'static str, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let thread = session.thread.unwrap_or(1);
        drop(session.client.request(command, json!({"threadId": thread})));
        if command != "pause" {
            self.resumed(cx);
        }
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let client = session.client.clone();
        let reply = client.request("disconnect", json!({"terminateDebuggee": true}));
        cx.spawn(async move |this, cx| {
            // give the adapter a moment to shut the program down
            let timer = cx
                .background_executor()
                .timer(std::time::Duration::from_secs(2));
            futures_lite_or(reply, timer).await;
            drop(client);
            let _ = this.update(cx, |this, cx| {
                this.end(t("Отладка остановлена", "Debugging stopped").to_owned(), cx)
            });
        })
        .detach();
    }

    fn end(&mut self, message: String, cx: &mut Context<Self>) {
        if let Some(session) = self.session.take() {
            session.client.kill();
        }
        self._run = None;
        self.print(&format!("■ {message}"));
        self.status = Status::Ended(message);
        set_stopped(None, cx);
        cx.notify();
    }
}

/// Whichever finishes first: the reply or the timer.
async fn futures_lite_or(reply: Receiver<reicod_dap::Response>, timer: impl std::future::Future) {
    use std::future::Future;
    use std::pin::pin;
    use std::task::Poll;
    let mut reply = pin!(reply.recv());
    let mut timer = pin!(timer);
    std::future::poll_fn(|cx| {
        if reply.as_mut().poll(cx).is_ready() || timer.as_mut().poll(cx).is_ready() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await
}

/// Runs the build step; the text is its output either way.
fn run_build(command: &[String], dir: &Path) -> Result<String, String> {
    let mut process = std::process::Command::new(&command[0]);
    process.args(&command[1..]).current_dir(dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        process.creation_flags(CREATE_NO_WINDOW);
    }
    let output = process
        .output()
        .map_err(|err| format!("{}: {err}", command[0]))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

impl Render for DebugPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let active = self.session.is_some();
        let stopped = self.is_stopped();

        let button = |id: &'static str,
                      glyph: &'static str,
                      tip: &'static str,
                      keys: &'static str,
                      enabled: bool| {
            div()
                .id(id)
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .text_sm()
                .when(enabled, |el| {
                    el.cursor_pointer().hover(|el| el.bg(theme.element_hover))
                })
                .text_color(if enabled {
                    theme.text
                } else {
                    theme.text_muted.opacity(0.5)
                })
                .child(glyph)
                .tooltip(Tooltip::text(tip, Some(keys.to_owned())))
        };
        let status: SharedString = match &self.status {
            Status::Idle => t(
                "Нажмите F5, чтобы начать отладку",
                "Press F5 to start debugging",
            )
            .into(),
            Status::Starting => t("Запуск…", "Starting…").into(),
            Status::Running => t("Выполняется", "Running").into(),
            Status::Stopped(reason) => crate::tr!(
                "Остановлено: {reason}",
                "Paused: {reason}",
                "Зупинено: {reason}"
            )
            .into(),
            Status::Ended(message) => message.clone().into(),
        };
        let name = self
            .session
            .as_ref()
            .map(|s| s.config.name.clone())
            .unwrap_or_default();

        let toolbar = div()
            .h(px(32.))
            .flex_none()
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                button(
                    "dbg-continue",
                    "▶",
                    t("Продолжить / начать", "Continue / start"),
                    "F5",
                    !active || stopped,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    let _ = this;
                    window.dispatch_action(Box::new(crate::workspace::StartDebugging), cx);
                })),
            )
            .child(
                button(
                    "dbg-pause",
                    "⏸",
                    t("Пауза", "Pause"),
                    "F6",
                    active && !stopped,
                )
                .on_click(cx.listener(|this, _, _, cx| this.command("pause", cx))),
            )
            .child(
                button(
                    "dbg-over",
                    "↷",
                    t("Шаг с обходом", "Step over"),
                    "F10",
                    stopped,
                )
                .on_click(cx.listener(|this, _, _, cx| this.command("next", cx))),
            )
            .child(
                button(
                    "dbg-into",
                    "↓",
                    t("Шаг с заходом", "Step into"),
                    "F11",
                    stopped,
                )
                .on_click(cx.listener(|this, _, _, cx| this.command("stepIn", cx))),
            )
            .child(
                button(
                    "dbg-out",
                    "↑",
                    t("Шаг с выходом", "Step out"),
                    "Shift+F11",
                    stopped,
                )
                .on_click(cx.listener(|this, _, _, cx| this.command("stepOut", cx))),
            )
            .child(
                button("dbg-stop", "■", t("Остановить", "Stop"), "Shift+F5", active)
                    .on_click(cx.listener(|this, _, _, cx| this.stop(cx))),
            )
            .child(div().w(px(8.)))
            .when(!name.is_empty(), |el| el.child(div().text_sm().child(name)))
            .child(div().text_xs().text_color(theme.text_muted).child(status));

        let column = |title: &'static str| {
            div().flex().flex_col().min_w_0().h_full().child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(title),
            )
        };

        // call stack
        let mut frames = div()
            .id("dbg-frames")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .text_xs();
        if let Some(session) = &self.session {
            for (ix, frame) in session.frames.iter().enumerate() {
                let selected = ix == session.frame;
                let place = frame
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| format!("{}:{}", n.to_string_lossy(), frame.line + 1))
                    .unwrap_or_default();
                frames = frames.child(
                    div()
                        .id(ElementId::NamedInteger("dbg-frame".into(), ix as u64))
                        .px_3()
                        .py_0p5()
                        .flex()
                        .justify_between()
                        .gap_2()
                        .cursor_pointer()
                        .when(selected, |el| el.bg(theme.element_selected))
                        .hover(|el| el.bg(theme.element_hover))
                        .when(frame.path.is_none(), |el| el.text_color(theme.text_muted))
                        .child(frame.name.clone())
                        .child(div().text_color(theme.text_muted).child(place))
                        .on_click(cx.listener(move |this, _, _, cx| this.select_frame(ix, cx))),
                );
            }
        }

        // variables, as a tree
        let mut variables = div()
            .id("dbg-vars")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .text_xs();
        if let Some(session) = &self.session {
            let mut rows = Vec::new();
            for (scope, vars) in &session.scopes {
                rows.push(
                    div()
                        .px_3()
                        .pt_1()
                        .text_color(theme.text_muted)
                        .child(scope.name.clone())
                        .into_any_element(),
                );
                variable_rows(vars, 0, session, &theme, cx, &mut rows);
            }
            variables = variables.children(rows);
        }

        let mut output = div()
            .id("dbg-output")
            .track_scroll(&self.output_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3()
            .text_xs()
            .font_family(theme.buffer_font_family.clone());
        for line in &self.output {
            output = output.child(div().child(line.clone()));
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.panel_background)
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        column(t("Стек вызовов", "Call stack"))
                            .w(px(260.))
                            .flex_none()
                            .border_r_1()
                            .border_color(theme.border)
                            .child(frames),
                    )
                    .child(
                        column(t("Переменные", "Variables"))
                            .w(px(340.))
                            .flex_none()
                            .border_r_1()
                            .border_color(theme.border)
                            .child(variables),
                    )
                    .child(column(t("Вывод", "Output")).flex_1().child(output)),
            )
    }
}

fn variable_rows(
    vars: &[Variable],
    depth: usize,
    session: &Session,
    theme: &reicod_ui::Theme,
    cx: &mut Context<DebugPanel>,
    rows: &mut Vec<gpui::AnyElement>,
) {
    for var in vars {
        let open = session.expanded.contains(&var.reference);
        let reference = var.reference;
        let arrow = match (reference != 0, open) {
            (false, _) => " ",
            (true, false) => "›",
            (true, true) => "⌄",
        };
        rows.push(
            div()
                .id(ElementId::NamedInteger(
                    format!("dbg-var-{depth}-{}", var.name).into(),
                    reference as u64,
                ))
                .pl(px(12. + 14. * depth as f32))
                .pr_3()
                .py_0p5()
                .flex()
                .gap_1()
                .when(reference != 0, |el| {
                    el.cursor_pointer().hover(|el| el.bg(theme.element_hover))
                })
                .child(div().w(px(10.)).text_color(theme.text_muted).child(arrow))
                .child(div().text_color(theme.text_accent).child(var.name.clone()))
                .child(div().text_color(theme.text_muted).child("="))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(var.value.clone()),
                )
                .children(
                    var.ty
                        .clone()
                        .map(|ty| div().text_color(theme.text_muted).child(ty)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if reference != 0 {
                        this.toggle_variable(reference, cx);
                    }
                }))
                .into_any_element(),
        );
        if open {
            if let Some(children) = session.children.get(&var.reference) {
                if depth < 12 {
                    variable_rows(children, depth + 1, session, theme, cx, rows);
                }
            }
        }
    }
}
