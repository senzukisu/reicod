//! Branch / stash / worktree switcher, opened from the title bar (like Zed's).

use std::path::PathBuf;

use gpui::{
    div, prelude::*, px, App, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle,
    SharedString, Subscription, Window,
};
use reicod_ui::theme;
use reicod_workspace::git_cli::{self, Branch, Stash, Worktree};

use crate::i18n::t;
use crate::picker::{Confirm, Dismiss, SelectNext, SelectPrev, KEY_CONTEXT};
use crate::text_input::{TextInput, TextInputEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitMode {
    Branches,
    Stashes,
    Worktrees,
}

pub enum GitPickerEvent {
    Dismissed,
    /// Files on disk may have changed (switch, stash pop).
    Changed(String),
    OpenWorktree(PathBuf),
    Failed(String),
}

impl EventEmitter<GitPickerEvent> for GitPicker {}

/// One row of the list.
enum Entry {
    CreateBranch(String),
    CreateWorktree(String),
    Branch(Branch),
    Stash(Stash),
    Worktree(Worktree),
}

pub struct GitPicker {
    root: PathBuf,
    mode: GitMode,
    input: Entity<TextInput>,
    branches: Vec<Branch>,
    stashes: Vec<Stash>,
    worktrees: Vec<Worktree>,
    entries: Vec<Entry>,
    selected: usize,
    loading: bool,
    error: Option<String>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl GitPicker {
    pub fn new(root: PathBuf, mode: GitMode, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("", cx));
        let subscription = cx.subscribe(&input, |this, _, event, cx| match event {
            TextInputEvent::Changed => this.update_entries(cx),
        });
        let mut this = Self {
            root,
            mode,
            input,
            branches: Vec::new(),
            stashes: Vec::new(),
            worktrees: Vec::new(),
            entries: Vec::new(),
            selected: 0,
            loading: true,
            error: None,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let task = cx.background_spawn(async move {
            (
                git_cli::branches(&root),
                git_cli::stashes(&root),
                git_cli::worktrees(&root),
            )
        });
        cx.spawn(async move |this, cx| {
            let (branches, stashes, worktrees) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match branches {
                    Ok(list) => this.branches = list,
                    Err(err) => this.error = Some(err.0),
                }
                this.stashes = stashes.unwrap_or_default();
                this.worktrees = worktrees.unwrap_or_default();
                this.update_entries(cx);
            });
        })
        .detach();
    }

    fn set_mode(&mut self, mode: GitMode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.update_entries(cx);
    }

    fn update_entries(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text().trim().to_owned();
        let lower = query.to_lowercase();
        let matches = |s: &str| lower.is_empty() || s.to_lowercase().contains(&lower);
        self.entries = match self.mode {
            GitMode::Branches => {
                let mut entries = Vec::new();
                let exact = self.branches.iter().any(|b| b.name == query);
                if !query.is_empty() && !exact {
                    entries.push(Entry::CreateBranch(query.clone()));
                }
                entries.extend(
                    self.branches
                        .iter()
                        .filter(|b| matches(&b.name))
                        .cloned()
                        .map(Entry::Branch),
                );
                entries
            }
            GitMode::Stashes => self
                .stashes
                .iter()
                .filter(|s| matches(&s.message))
                .cloned()
                .map(Entry::Stash)
                .collect(),
            GitMode::Worktrees => {
                let mut entries = Vec::new();
                if !query.is_empty() {
                    entries.push(Entry::CreateWorktree(query.clone()));
                }
                entries.extend(
                    self.worktrees
                        .iter()
                        .filter(|w| {
                            matches(&w.path.to_string_lossy())
                                || w.branch.as_deref().is_some_and(matches)
                        })
                        .cloned()
                        .map(Entry::Worktree),
                );
                entries
            }
        };
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = ix;
        self.scroll.scroll_to_item(ix);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        if !self.entries.is_empty() {
            self.select((self.selected + 1) % self.entries.len(), cx);
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        if !self.entries.is_empty() {
            let len = self.entries.len();
            self.select((self.selected + len - 1) % len, cx);
        }
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(GitPickerEvent::Dismissed);
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(self.selected) else {
            return;
        };
        let root = self.root.clone();
        let event = match entry {
            Entry::Branch(b) if b.is_current => GitPickerEvent::Dismissed,
            Entry::Branch(b) => done(
                git_cli::switch_branch(&root, &b.name),
                t("Ветка {}", "Switched to {}").to_owned(),
                &b.name,
            ),
            Entry::CreateBranch(name) => done(
                git_cli::create_branch(&root, name),
                t("Новая ветка {}", "Created branch {}").to_owned(),
                name,
            ),
            Entry::Stash(s) => done(
                git_cli::stash_pop(&root, s.index),
                t("Применён {}", "Applied {}").to_owned(),
                &format!("stash@{{{}}}", s.index),
            ),
            Entry::Worktree(w) => GitPickerEvent::OpenWorktree(w.path.clone()),
            Entry::CreateWorktree(name) => match git_cli::add_worktree(&root, name) {
                Ok(path) => GitPickerEvent::OpenWorktree(path),
                Err(err) => GitPickerEvent::Failed(err.0),
            },
        };
        cx.emit(event);
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let tab = |mode: GitMode, label: &'static str, cx: &mut Context<Self>| {
            let active = self.mode == mode;
            div()
                .id(label)
                .px_3()
                .py_0p5()
                .rounded_sm()
                .cursor_pointer()
                .text_color(if active { theme.text } else { theme.text_muted })
                .when(active, |el| el.bg(theme.element_selected))
                .hover(|el| el.bg(theme.element_hover))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.set_mode(mode, cx)))
        };
        div()
            .flex()
            .gap_1()
            .p_0p5()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .child(tab(GitMode::Branches, t("Ветки", "Branches"), cx))
            .child(tab(GitMode::Stashes, t("Stash", "Stashes"), cx))
            .child(tab(GitMode::Worktrees, "Worktrees", cx))
    }

    fn render_entry(&self, ix: usize, entry: &Entry, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let selected = ix == self.selected;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);

        let (mark, title, details): (&str, SharedString, Option<SharedString>) = match entry {
            Entry::CreateBranch(name) => (
                "+",
                crate::tr!(
                    "Создать ветку «{name}»",
                    "Create branch \"{name}\"",
                    "Створити гілку «{name}»"
                )
                .into(),
                None,
            ),
            Entry::CreateWorktree(name) => (
                "+",
                crate::tr!(
                    "Создать worktree «{name}» на новой ветке",
                    "Create worktree \"{name}\" on a new branch",
                    "Створити worktree «{name}» на новій гілці"
                )
                .into(),
                None,
            ),
            Entry::Branch(b) => (
                if b.is_current { "✓" } else { "" },
                b.name.clone().into(),
                Some(format!("{} • {} • {}", b.author, ago(now - b.time), b.subject).into()),
            ),
            Entry::Stash(s) => (
                "",
                s.message.clone().into(),
                Some(format!("stash@{{{}}} • {}", s.index, ago(now - s.time)).into()),
            ),
            Entry::Worktree(w) => {
                let current = dunce_eq(&w.path, &self.root);
                let name = w
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let title = if w.is_main {
                    crate::tr!("{name} (основной)", "{name} (main)", "{name} (основний)")
                } else {
                    name
                };
                let branch = w.branch.clone().unwrap_or_else(|| "detached".into());
                (
                    if current { "✓" } else { "" },
                    title.into(),
                    Some(format!("{branch} • {} • {}", w.short_sha, w.path.display()).into()),
                )
            }
        };

        div()
            .id(ix)
            .mx_1()
            .px_2()
            .py_1()
            .rounded_md()
            .flex()
            .gap_2()
            .cursor_pointer()
            .when(selected, |el| el.bg(theme.element_selected))
            .when(!selected, |el| el.hover(|el| el.bg(theme.element_hover)))
            .child(
                div()
                    .w(px(14.))
                    .flex_none()
                    .text_color(theme.text_accent)
                    .child(mark),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_color(theme.text).child(title))
                    .children(details.map(|d| {
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(d)
                    })),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select(ix, cx);
                this.confirm(&Confirm, window, cx);
            }))
    }
}

fn done(result: Result<(), git_cli::GitError>, template: String, name: &str) -> GitPickerEvent {
    match result {
        Ok(()) => GitPickerEvent::Changed(template.replace("{}", name)),
        Err(err) => GitPickerEvent::Failed(err.0),
    }
}

fn dunce_eq(a: &std::path::Path, b: &std::path::Path) -> bool {
    let norm = |p: &std::path::Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// "3 дня назад" / "3 days ago".
pub(crate) fn ago(seconds: i64) -> String {
    let s = seconds.max(0);
    let (n, ru, uk, en) = match s {
        0..60 => return t("только что", "just now").into(),
        60..3600 => (s / 60, "мин", "хв", "min"),
        3600..86400 => (s / 3600, "ч", "год", "h"),
        86400..604800 => (s / 86400, "дн", "дн", "d"),
        604800..2592000 => (s / 604800, "нед", "тиж", "w"),
        2592000..31536000 => (s / 2592000, "мес", "міс", "mo"),
        _ => (s / 31536000, "г", "р", "y"),
    };
    match crate::i18n::lang() {
        crate::i18n::Lang::Ru => format!("{n} {ru} назад"),
        crate::i18n::Lang::Uk => format!("{n} {uk} тому"),
        crate::i18n::Lang::En => format!("{n}{en} ago"),
    }
}

impl Focusable for GitPicker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for GitPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let placeholder = match self.mode {
            GitMode::Branches => t(
                "Переключиться или ввести имя новой ветки…",
                "Switch or type to create a branch…",
            ),
            GitMode::Stashes => t("Найти stash…", "Find a stash…"),
            GitMode::Worktrees => t(
                "Найти worktree или ввести имя нового…",
                "Find a worktree or type to create…",
            ),
        };
        self.input
            .update(cx, |input, _| input.set_placeholder(placeholder));

        let rows: Vec<_> = std::mem::take(&mut self.entries)
            .into_iter()
            .collect::<Vec<_>>();
        let rendered: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(ix, e)| self.render_entry(ix, e, cx).into_any_element())
            .collect();
        self.entries = rows;

        let empty = match (&self.error, self.loading) {
            (Some(err), _) => Some(SharedString::from(err.clone())),
            (None, true) => Some(t("Загрузка…", "Loading…").into()),
            (None, false) if self.entries.is_empty() => Some(t("Пусто", "Nothing here").into()),
            _ => None,
        };
        let section = match self.mode {
            GitMode::Branches => t("Локальные ветки", "Local branches"),
            GitMode::Stashes => "Stash",
            GitMode::Worktrees => "Worktrees",
        };

        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::dismiss))
            .on_mouse_down_out(
                cx.listener(|this, _, window, cx| this.dismiss(&Dismiss, window, cx)),
            )
            .w(px(560.))
            .flex()
            .flex_col()
            .bg(theme.panel_background)
            .border_1()
            .border_color(theme.border)
            .rounded_lg()
            .shadow_lg()
            .overflow_hidden()
            .child(div().p_2().child(self.render_tabs(cx)))
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(self.input.clone()),
            )
            .child(
                div()
                    .px_3()
                    .pt_2()
                    .pb_1()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(section),
            )
            .child(
                div()
                    .id("git-picker-list")
                    .max_h(px(420.))
                    .pb_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rendered)
                    .children(
                        empty.map(|text| {
                            div().px_3().py_2().text_color(theme.text_muted).child(text)
                        }),
                    ),
            )
    }
}
