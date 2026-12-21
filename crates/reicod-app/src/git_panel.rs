//! Ctrl+Shift+G: the git panel in the left sidebar. Changed files with
//! staging, the commit box, conflicts, pull and push, and the history.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    actions, div, prelude::*, px, AnyElement, App, Context, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Hsla, SharedString, Task, Window,
};
use reicod_ui::theme;
use reicod_workspace::git_status::{self as git, Change, Commit, Kind, Status};

use crate::assets::icon;
use crate::i18n::t;
use crate::text_input::TextInput;

actions!(git_panel, [CommitStaged]);

pub const KEY_CONTEXT: &str = "GitPanel";
/// While the panel is open, changes made elsewhere show up this often.
const POLL: Duration = Duration::from_secs(3);
const HISTORY: usize = 300;

pub enum GitPanelEvent {
    OpenFile(PathBuf),
    /// Files on disk or HEAD changed: open editors should re-read.
    Changed,
}

impl EventEmitter<GitPanelEvent> for GitPanel {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Changes,
    History,
}

pub struct GitPanel {
    focus_handle: FocusHandle,
    root: Option<PathBuf>,
    visible: bool,
    /// Polling git behind another window would be work nobody sees.
    window_active: bool,
    tab: Tab,
    /// `Err` when the folder isn't a repository (or git is missing).
    status: Option<Result<Status, String>>,
    log: Vec<Commit>,
    /// The commit opened in the history, with its files.
    expanded: Option<(String, Vec<(Kind, String)>)>,
    message: Entity<TextInput>,
    /// Amending: the whole message of the last commit, the field shows its first line.
    amend: Option<String>,
    /// What runs now, like "Pushing…".
    busy: Option<&'static str>,
    error: Option<String>,
    /// A discard waits for a second click on the same file.
    confirm_discard: Option<String>,
    _poll: Task<()>,
    _job: Option<Task<()>>,
}

impl GitPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let message = cx.new(|cx| TextInput::translated("Сообщение коммита", "Commit message", cx));
        let poll = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POLL).await;
            let alive = this.update(cx, |this, cx| {
                if this.visible && this.window_active && this.busy.is_none() {
                    this.refresh(cx);
                }
            });
            if alive.is_err() {
                return;
            }
        });
        Self {
            focus_handle: cx.focus_handle(),
            root: None,
            visible: false,
            window_active: true,
            tab: Tab::Changes,
            status: None,
            log: Vec::new(),
            expanded: None,
            message,
            amend: None,
            busy: None,
            error: None,
            confirm_discard: None,
            _poll: poll,
            _job: None,
        }
    }

    pub fn set_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.root = Some(root);
        self.status = None;
        self.log.clear();
        self.expanded = None;
        self.amend = None;
        self.error = None;
        self.refresh(cx);
    }

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if visible {
            self.refresh(cx);
        }
    }

    pub fn set_window_active(&mut self, active: bool) {
        self.window_active = active;
    }

    pub fn focus_message(&self, window: &mut Window, cx: &mut App) {
        self.message.focus_handle(cx).focus(window, cx);
    }

    /// Re-reads status (and the history when it's shown) in the background.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let with_log = self.tab == Tab::History || self.log.is_empty();
        let read = cx.background_spawn(async move {
            let status = git::status(&root).map_err(|e| e.0);
            let log = if with_log && status.is_ok() {
                git::log(&root, HISTORY).ok()
            } else {
                None
            };
            (status, log)
        });
        cx.spawn(async move |this, cx| {
            let (status, log) = read.await;
            let _ = this.update(cx, |this, cx| {
                let status = Some(status);
                let changed = this.status != status || log.as_ref().is_some_and(|l| *l != this.log);
                this.status = status;
                if let Some(log) = log {
                    this.log = log;
                }
                if changed {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Runs a git command in the background, then re-reads everything.
    fn run(
        &mut self,
        label: &'static str,
        job: impl FnOnce(&std::path::Path) -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label);
        self.error = None;
        self.confirm_discard = None;
        cx.notify();
        let task = cx.background_spawn(async move { job(&root) });
        self._job = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                if let Err(err) = result {
                    this.error = Some(err);
                }
                this.log.clear();
                this.refresh(cx);
                cx.emit(GitPanelEvent::Changed);
                cx.notify();
            });
        }));
    }

    fn status(&self) -> Option<&Status> {
        self.status.as_ref()?.as_ref().ok()
    }

    fn stage(&mut self, path: String, cx: &mut Context<Self>) {
        self.run(
            t("Добавляем…", "Staging…"),
            move |root| git::stage(root, &[&path]).map_err(|e| e.0),
            cx,
        );
    }

    fn unstage(&mut self, path: String, cx: &mut Context<Self>) {
        let unborn = self.status().is_some_and(|s| s.unborn);
        self.run(
            t("Убираем…", "Unstaging…"),
            move |root| git::unstage(root, &[&path], unborn).map_err(|e| e.0),
            cx,
        );
    }

    fn stage_all(&mut self, cx: &mut Context<Self>) {
        self.run(
            t("Добавляем…", "Staging…"),
            |root| git::stage_all(root).map_err(|e| e.0),
            cx,
        );
    }

    fn unstage_all(&mut self, cx: &mut Context<Self>) {
        let Some(status) = self.status() else { return };
        let unborn = status.unborn;
        let paths: Vec<String> = status.staged().map(|c| c.path.clone()).collect();
        self.run(
            t("Убираем…", "Unstaging…"),
            move |root| {
                let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
                git::unstage(root, &paths, unborn).map_err(|e| e.0)
            },
            cx,
        );
    }

    fn discard(&mut self, change: Change, cx: &mut Context<Self>) {
        if self.confirm_discard.as_deref() != Some(change.path.as_str()) {
            self.confirm_discard = Some(change.path);
            cx.notify();
            return;
        }
        self.run(
            t("Отменяем…", "Discarding…"),
            move |root| git::discard(root, &change).map_err(|e| e.0),
            cx,
        );
    }

    fn take_side(&mut self, path: String, ours: bool, cx: &mut Context<Self>) {
        self.run(
            t("Решаем конфликт…", "Resolving…"),
            move |root| git::take_side(root, &path, ours).map_err(|e| e.0),
            cx,
        );
    }

    fn mark_resolved(&mut self, path: String, cx: &mut Context<Self>) {
        self.stage(path, cx);
    }

    fn abort_merge(&mut self, cx: &mut Context<Self>) {
        self.run(
            t("Отменяем слияние…", "Aborting the merge…"),
            |root| git::abort_merge(root).map_err(|e| e.0),
            cx,
        );
    }

    fn toggle_amend(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        // changing a commit that is already on the remote would make the next
        // push fail; that needs a force push, which the panel doesn't do
        let pushed = self
            .status()
            .is_some_and(|s| s.upstream.is_some() && s.ahead_behind.is_some_and(|(a, _)| a == 0));
        if self.amend.take().is_some() {
            self.message.update(cx, |m, cx| m.clear(cx));
        } else if pushed {
            self.error = Some(
                t(
                    "Последний коммит уже отправлен, его не изменить",
                    "The last commit is already pushed and can't be changed",
                )
                .into(),
            );
        } else if let Some(root) = &self.root {
            let last = git::last_message(root).unwrap_or_default();
            let first = last.lines().next().unwrap_or("").to_owned();
            self.message.update(cx, |m, cx| m.set_text(&first, cx));
            self.amend = Some(last);
        }
        self.focus_message(window, cx);
        cx.notify();
    }

    fn commit(&mut self, _: &CommitStaged, _: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.status() else { return };
        if status.changes.is_empty() && self.amend.is_none() && status.merging.is_none() {
            self.error = Some(t("Нечего коммитить", "Nothing to commit").into());
            cx.notify();
            return;
        }
        let text = self.message.read(cx).text().trim().to_owned();
        if text.is_empty() {
            self.error = Some(t("Напишите сообщение коммита", "Write a commit message").into());
            cx.notify();
            return;
        }
        if status.conflicts().next().is_some() {
            self.error = Some(t("Сначала решите конфликты", "Resolve the conflicts first").into());
            cx.notify();
            return;
        }
        // the one-line field holds the first line; keep the body of an amended commit
        let message = match &self.amend {
            Some(old) if old.lines().next().unwrap_or("") == text => old.clone(),
            _ => text,
        };
        let amend = self.amend.is_some();
        let stage_all = status.staged().next().is_none();
        if stage_all && status.changes.is_empty() && !amend && status.merging.is_none() {
            self.error = Some(t("Нечего коммитить", "Nothing to commit").into());
            cx.notify();
            return;
        }
        self.message.update(cx, |m, cx| m.clear(cx));
        self.amend = None;
        self.run(
            t("Коммитим…", "Committing…"),
            move |root| {
                if stage_all {
                    git::stage_all(root).map_err(|e| e.0)?;
                }
                git::commit(root, &message, amend).map_err(|e| e.0)
            },
            cx,
        );
    }

    /// The GitHub sign-in, for pushing and pulling GitHub repositories without
    /// a password window.
    fn remote_env(cx: &App) -> Vec<(String, String)> {
        crate::account::account(cx)
            .read(cx)
            .session()
            .map(|(token, _, _)| reicod_workspace::notes_sync::github_env(&token))
            .unwrap_or_default()
    }

    fn push(&mut self, cx: &mut Context<Self>) {
        let publish = self.status().is_some_and(|s| s.upstream.is_none());
        let env = Self::remote_env(cx);
        self.run(
            t("Отправляем…", "Pushing…"),
            move |root| git::push(root, publish, &env).map_err(|e| e.0),
            cx,
        );
    }

    fn pull(&mut self, cx: &mut Context<Self>) {
        let env = Self::remote_env(cx);
        self.run(
            t("Получаем…", "Pulling…"),
            move |root| git::pull(root, &env).map_err(|e| e.0),
            cx,
        );
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let env = Self::remote_env(cx);
        self.run(
            t("Проверяем…", "Fetching…"),
            move |root| git::fetch(root, &env).map_err(|e| e.0),
            cx,
        );
    }

    fn open(&self, path: &str, cx: &mut Context<Self>) {
        if let Some(root) = &self.root {
            let full = root.join(path);
            if full.is_file() {
                cx.emit(GitPanelEvent::OpenFile(full));
            }
        }
    }

    fn expand(&mut self, sha: String, cx: &mut Context<Self>) {
        if self.expanded.as_ref().is_some_and(|(s, _)| *s == sha) {
            self.expanded = None;
            cx.notify();
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let read = cx.background_spawn({
            let sha = sha.clone();
            async move { git::commit_files(&root, &sha).unwrap_or_default() }
        });
        cx.spawn(async move |this, cx| {
            let files = read.await;
            let _ = this.update(cx, |this, cx| {
                this.expanded = Some((sha, files));
                cx.notify();
            });
        })
        .detach();
    }
}

fn kind_color(kind: Kind, cx: &App) -> Hsla {
    let theme = theme(cx);
    match kind {
        Kind::Added | Kind::Untracked => theme.git_added,
        Kind::Deleted | Kind::Conflict => theme.git_deleted,
        Kind::Modified | Kind::Renamed => theme.git_modified,
    }
}

fn split(path: &str) -> (String, String) {
    match path.rsplit_once('/') {
        Some((dir, name)) => (name.to_owned(), dir.to_owned()),
        None => (path.to_owned(), String::new()),
    }
}

/// A small text button.
fn small(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    color: Hsla,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = theme(cx);
    div()
        .id(id)
        .flex_none()
        .px_1p5()
        .rounded_sm()
        .text_xs()
        .text_color(color)
        .cursor_pointer()
        .hover(|el| el.bg(theme.element_hover))
        .child(label.into())
}

impl GitPanel {
    fn file_row(
        &self,
        id: SharedString,
        path: &str,
        kind: Kind,
        actions: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = theme(cx).clone();
        let (name, dir) = split(path);
        let open = path.to_owned();
        div()
            .id(id)
            .group("git-row")
            .mx_1()
            .px_2()
            .h(px(24.))
            .rounded_md()
            .flex()
            .items_center()
            .gap_1p5()
            .cursor_pointer()
            .hover(|el| el.bg(theme.element_hover))
            .child(
                div()
                    .w(px(12.))
                    .flex_none()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(kind_color(kind, cx))
                    .child(kind.letter()),
            )
            .child(
                div()
                    .flex_none()
                    .text_sm()
                    .when(kind == Kind::Deleted, |el| el.line_through())
                    .child(name),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(dir),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_0p5()
                    .invisible()
                    .group_hover("git-row", |el| el.visible())
                    .children(actions),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open(&open, cx)))
            .into_any_element()
    }

    fn section(&self, title: String, action: Option<AnyElement>, cx: &App) -> AnyElement {
        let theme = theme(cx);
        div()
            .px_3()
            .pt_3()
            .pb_1()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child(title),
            )
            .children(action)
            .into_any_element()
    }

    fn render_changes(&self, status: &Status, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = theme(cx).clone();
        let mut out = Vec::new();

        if let Some(message) = &status.merging {
            let title = message.lines().next().unwrap_or("").to_owned();
            out.push(
                div()
                    .mx_2()
                    .mt_2()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.git_modified.opacity(0.5))
                    .bg(theme.git_modified.opacity(0.08))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_xs()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t("Идёт слияние", "Merge in progress")),
                    )
                    .child(div().text_color(theme.text_muted).child(title))
                    .child(
                        div().flex().child(
                            small(
                                "git-abort",
                                t("Отменить слияние", "Abort merge"),
                                theme.error,
                                cx,
                            )
                            .border_1()
                            .border_color(theme.error.opacity(0.4))
                            .on_click(cx.listener(|this, _, _, cx| this.abort_merge(cx))),
                        ),
                    )
                    .into_any_element(),
            );
        }

        let conflicts: Vec<Change> = status.conflicts().cloned().collect();
        if !conflicts.is_empty() {
            let n = conflicts.len();
            out.push(self.section(
                crate::tr!("Конфликты ({n})", "Conflicts ({n})", "Конфлікти ({n})"),
                None,
                cx,
            ));
            for change in conflicts {
                let (p1, p2, p3) = (
                    change.path.clone(),
                    change.path.clone(),
                    change.path.clone(),
                );
                let actions = vec![
                    small(
                        SharedString::from(format!("ours-{p1}")),
                        t("Мои", "Ours"),
                        theme.text_accent,
                        cx,
                    )
                    .tooltip(crate::tooltip::Tooltip::text(
                        t("Оставить версию этой ветки", "Keep this branch's version"),
                        None,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.take_side(p1.clone(), true, cx)
                    }))
                    .into_any_element(),
                    small(
                        SharedString::from(format!("theirs-{p2}")),
                        t("Их", "Theirs"),
                        theme.text_accent,
                        cx,
                    )
                    .tooltip(crate::tooltip::Tooltip::text(
                        t("Взять входящую версию", "Take the incoming version"),
                        None,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.take_side(p2.clone(), false, cx)
                    }))
                    .into_any_element(),
                    small(
                        SharedString::from(format!("done-{p3}")),
                        "✓",
                        theme.git_added,
                        cx,
                    )
                    .tooltip(crate::tooltip::Tooltip::text(
                        t(
                            "Отметить решённым: маркеры уже убраны вручную",
                            "Mark resolved: the markers are already fixed by hand",
                        ),
                        None,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.mark_resolved(p3.clone(), cx)
                    }))
                    .into_any_element(),
                ];
                out.push(self.file_row(
                    format!("c-{}", change.path).into(),
                    &change.path,
                    Kind::Conflict,
                    actions,
                    cx,
                ));
            }
        }

        let staged: Vec<Change> = status.staged().cloned().collect();
        if !staged.is_empty() {
            let n = staged.len();
            let all = small(
                "git-unstage-all",
                t("Убрать все", "Unstage all"),
                theme.text_muted,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.unstage_all(cx)))
            .into_any_element();
            out.push(self.section(
                crate::tr!("Подготовлено ({n})", "Staged ({n})", "Підготовлено ({n})"),
                Some(all),
                cx,
            ));
            for change in staged {
                let path = change.path.clone();
                let actions =
                    vec![
                        small(SharedString::from(format!("u-{path}")), "−", theme.text, cx)
                            .tooltip(crate::tooltip::Tooltip::text(
                                t("Убрать из коммита", "Unstage"),
                                None,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.unstage(path.clone(), cx)
                            }))
                            .into_any_element(),
                    ];
                out.push(self.file_row(
                    format!("s-{}", change.path).into(),
                    &change.path,
                    change.staged.unwrap_or(Kind::Modified),
                    actions,
                    cx,
                ));
            }
        }

        let unstaged: Vec<Change> = status.unstaged().cloned().collect();
        if !unstaged.is_empty() {
            let n = unstaged.len();
            let all = small(
                "git-stage-all",
                t("Добавить все", "Stage all"),
                theme.text_muted,
                cx,
            )
            .on_click(cx.listener(|this, _, _, cx| this.stage_all(cx)))
            .into_any_element();
            out.push(self.section(
                crate::tr!("Изменения ({n})", "Changes ({n})", "Зміни ({n})"),
                Some(all),
                cx,
            ));
            for change in unstaged {
                let path = change.path.clone();
                let confirming = self.confirm_discard.as_deref() == Some(path.as_str());
                let to_discard = change.clone();
                let discard = if confirming {
                    small(
                        SharedString::from(format!("d-{path}")),
                        t("Точно?", "Sure?"),
                        theme.error,
                        cx,
                    )
                    .border_1()
                    .border_color(theme.error.opacity(0.5))
                } else {
                    small(
                        SharedString::from(format!("d-{path}")),
                        "↺",
                        theme.text_muted,
                        cx,
                    )
                };
                let actions = vec![
                    discard
                        .tooltip(crate::tooltip::Tooltip::text(
                            if change.unstaged == Some(Kind::Untracked) {
                                t("Удалить новый файл", "Delete the new file")
                            } else {
                                t("Отменить изменения", "Discard changes")
                            },
                            None,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.discard(to_discard.clone(), cx)
                        }))
                        .into_any_element(),
                    small(SharedString::from(format!("a-{path}")), "+", theme.text, cx)
                        .tooltip(crate::tooltip::Tooltip::text(
                            t("Добавить в коммит", "Stage"),
                            None,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.stage(path.clone(), cx)
                        }))
                        .into_any_element(),
                ];
                out.push(self.file_row(
                    format!("w-{}", change.path).into(),
                    &change.path,
                    change.unstaged.unwrap_or(Kind::Modified),
                    actions,
                    cx,
                ));
                if confirming {
                    out.push(
                        div()
                            .px_3()
                            .pb_1()
                            .text_xs()
                            .text_color(theme.error)
                            .child(t(
                                "Ещё раз — и изменения пропадут. Вернуть их будет нельзя.",
                                "Once more and the changes are gone for good.",
                            ))
                            .into_any_element(),
                    );
                }
            }
        }

        if status.changes.is_empty() && status.merging.is_none() {
            out.push(
                div()
                    .px_3()
                    .py_4()
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child(t("Изменений нет", "No changes"))
                    .into_any_element(),
            );
        }
        out
    }

    fn render_history(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = theme(cx).clone();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let mut out = Vec::new();
        if self.log.is_empty() {
            out.push(
                div()
                    .px_3()
                    .py_4()
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child(t("Коммитов пока нет", "No commits yet"))
                    .into_any_element(),
            );
        }
        for (ix, commit) in self.log.iter().enumerate() {
            let open = self
                .expanded
                .as_ref()
                .filter(|(sha, _)| *sha == commit.sha)
                .map(|(_, files)| files.clone());
            let sha = commit.sha.clone();
            let refs = commit
                .refs
                .split(", ")
                .filter(|r| !r.is_empty())
                .map(|r| {
                    r.trim_start_matches("HEAD -> ")
                        .trim_start_matches("tag: ")
                        .to_owned()
                })
                .collect::<Vec<_>>();
            out.push(
                div()
                    .id(("commit", ix))
                    .mx_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(open.is_some(), |el| el.bg(theme.element_selected))
                    .hover(|el| el.bg(theme.element_hover))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_sm()
                            .child(commit.subject.clone()),
                    )
                    // branches and tags under the subject, so it keeps its width
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!(
                                        "{} · {} · {}",
                                        commit.short_sha,
                                        commit.author,
                                        crate::git_picker::ago(now - commit.time)
                                    )),
                            )
                            .children(refs.into_iter().map(|r| {
                                div()
                                    .flex_none()
                                    .px_1()
                                    .rounded_sm()
                                    .text_xs()
                                    .text_color(theme.text_accent)
                                    .bg(theme.text_accent.opacity(0.1))
                                    .child(r)
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.expand(sha.clone(), cx)))
                    .into_any_element(),
            );
            if let Some(files) = open {
                for (fx, (kind, path)) in files.into_iter().enumerate() {
                    let row =
                        self.file_row(format!("h-{ix}-{fx}").into(), &path, kind, Vec::new(), cx);
                    out.push(div().pl_3().child(row).into_any_element());
                }
            }
        }
        out
    }
}

impl Focusable for GitPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GitPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let panel = div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::commit))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.panel_background);

        let status = match &self.status {
            None => {
                return panel.child(div().p_3().text_sm().text_color(theme.text_muted).child(
                    if self.root.is_some() {
                        t("Читаем git…", "Reading git…")
                    } else {
                        t("Папка не открыта", "No folder open")
                    },
                ));
            }
            Some(Err(_)) => {
                return panel.child(div().p_3().text_sm().text_color(theme.text_muted).child(t(
                    "Эта папка не git-репозиторий, или git не установлен.",
                    "This folder isn't a git repository, or git isn't installed.",
                )));
            }
            Some(Ok(status)) => status.clone(),
        };

        let tab = |id: &'static str, label: &'static str, which: Tab, cx: &mut Context<Self>| {
            let on = self.tab == which;
            div()
                .id(id)
                .px_2()
                .py_1()
                .rounded_md()
                .text_sm()
                .cursor_pointer()
                .text_color(if on { theme.text } else { theme.text_muted })
                .when(on, |el| el.bg(theme.element_selected))
                .hover(|el| el.bg(theme.element_hover))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tab = which;
                    this.refresh(cx);
                    cx.notify();
                }))
        };
        let count = status.changes.len();
        let header = div()
            .px_2()
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                tab(
                    "git-tab-changes",
                    t("Изменения", "Changes"),
                    Tab::Changes,
                    cx,
                )
                .flex()
                .items_center()
                .gap_1p5()
                .when(count > 0, |el| {
                    el.child(
                        div()
                            .px_1p5()
                            .rounded_full()
                            .text_xs()
                            .text_color(theme.text_accent)
                            .bg(theme.text_accent.opacity(0.15))
                            .child(count.to_string()),
                    )
                }),
            )
            .child(tab(
                "git-tab-history",
                t("История", "History"),
                Tab::History,
                cx,
            ))
            .child(div().flex_1())
            .child(
                div()
                    .id("git-fetch")
                    .p_1()
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|el| el.bg(theme.element_hover))
                    .child(
                        gpui::svg()
                            .path("icons/refresh.svg")
                            .size(px(14.))
                            .text_color(theme.text_muted),
                    )
                    .tooltip(crate::tooltip::Tooltip::text(
                        t("Проверить удалённый репозиторий", "Fetch from the remote"),
                        None,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| this.fetch(cx))),
            );

        // pull / push
        let sync = {
            let (label, tip) = match (status.ahead_behind, &status.upstream) {
                (Some((ahead, behind)), Some(upstream)) => (
                    format!("↑{ahead} ↓{behind}"),
                    crate::tr!(
                        "Относительно {upstream}",
                        "Compared with {upstream}",
                        "Відносно {upstream}"
                    ),
                ),
                _ => (
                    t("Ветка не опубликована", "Branch not published").to_owned(),
                    String::new(),
                ),
            };
            let published = status.upstream.is_some();
            let behind = status.ahead_behind.is_some_and(|(_, b)| b > 0);
            let ahead = status.ahead_behind.is_some_and(|(a, _)| a > 0);
            div()
                .px_3()
                .py_1p5()
                .flex()
                .items_center()
                .gap_1()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .id("git-sync-label")
                        .flex_1()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .when(!tip.is_empty(), |el| {
                            el.tooltip(crate::tooltip::Tooltip::text(tip, None))
                        })
                        .child(label),
                )
                .when(published, |el| {
                    el.child(
                        small(
                            "git-pull",
                            t("Получить", "Pull"),
                            if behind {
                                theme.text_accent
                            } else {
                                theme.text_muted
                            },
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.pull(cx))),
                    )
                })
                .child(
                    small(
                        "git-push",
                        if published {
                            t("Отправить", "Push")
                        } else {
                            t("Опубликовать", "Publish")
                        },
                        if ahead || !published {
                            theme.text_accent
                        } else {
                            theme.text_muted
                        },
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.push(cx))),
                )
        };

        let body: Vec<AnyElement> = match self.tab {
            Tab::Changes => {
                let nothing_staged = status.staged().next().is_none();
                // nothing to commit: the button stays, quietly
                let can_commit =
                    !status.changes.is_empty() || self.amend.is_some() || status.merging.is_some();
                let commit_label = match (self.amend.is_some(), nothing_staged) {
                    (true, _) => t("Изменить коммит", "Amend commit"),
                    (false, true) => t("Коммит всех", "Commit all"),
                    (false, false) => t("Коммит", "Commit"),
                };
                let amend_on = self.amend.is_some();
                let writing = self.message.focus_handle(cx).is_focused(window);
                let mut out = vec![div()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .border_1()
                            .border_color(if writing {
                                theme.text_accent
                            } else {
                                theme.border
                            })
                            .bg(theme.editor_background)
                            .child(self.message.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("git-amend")
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .text_xs()
                                    .cursor_pointer()
                                    .text_color(if amend_on {
                                        theme.text_accent
                                    } else {
                                        theme.text_muted
                                    })
                                    .child(
                                        div()
                                            .size(px(14.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(if amend_on {
                                                theme.text_accent
                                            } else {
                                                theme.text_muted
                                            })
                                            .when(amend_on, |el| {
                                                el.bg(theme.text_accent).child(icon(
                                                    "check",
                                                    10.,
                                                    theme.editor_background,
                                                ))
                                            }),
                                    )
                                    .child(t("Изменить последний", "Amend last"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_amend(window, cx)
                                    })),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .id("git-commit")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .text_sm()
                                    .cursor_pointer()
                                    .when(can_commit, |el| {
                                        el.bg(theme.text_accent)
                                            .text_color(theme.editor_background)
                                            .hover(|el| el.bg(theme.text_accent.opacity(0.85)))
                                    })
                                    .when(!can_commit, |el| {
                                        el.bg(theme.element_hover).text_color(theme.text_muted)
                                    })
                                    .child(commit_label)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.commit(&CommitStaged, window, cx)
                                    })),
                            ),
                    )
                    .into_any_element()];
                out.extend(self.render_changes(&status, cx));
                out
            }
            Tab::History => self.render_history(cx),
        };

        let line = self
            .busy
            .map(|b| (b.to_owned(), false))
            .or_else(|| self.error.clone().map(|e| (e, true)));

        panel
            .child(header)
            .child(sync)
            .children(line.map(|(text, error)| {
                div()
                    .id("git-message")
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(if error { theme.error } else { theme.text_muted })
                    .child(text)
                    .when(error, |el| {
                        el.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                            this.error = None;
                            cx.notify();
                        }))
                    })
            }))
            .child(
                div()
                    .id("git-body")
                    .flex_1()
                    .min_h_0()
                    .pb_2()
                    .overflow_y_scroll()
                    .children(body),
            )
    }
}
