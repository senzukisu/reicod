//! Editor view. `EditorView` owns the state and handles actions/mouse;
//! `EditorElement` lays out and paints only the visible lines each frame.
//! Typed text (any layout, IME, emoji picker) arrives through
//! `EntityInputHandler`, not key events.

use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    actions, fill, font, point, prelude::*, px, size, App, Bounds, ClipboardItem, ContentMask,
    Context, CursorStyle, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, GlobalElementId, Hitbox, HitboxBehavior, Hsla, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollEvent,
    ShapedLine, Style, Task, TextRun, UTF16Selection, UnderlineStyle, Window,
};
use reicod_editor::diff::{self, Change, Hunk};
use reicod_editor::search::{self, Search};
use reicod_editor::{Buffer, EditorState, SearchQuery};
use reicod_settings::{Autosave, CursorShape};
use reicod_syntax::Syntax;
use reicod_ui::theme;

use crate::find_bar::FindBar;

mod element;

pub(crate) use element::utf16_to_char_in;
use element::{byte_to_char, char_to_byte, EditorElement, TEXT_PADDING_LEFT};

actions!(
    editor,
    [
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        MoveWordLeft,
        MoveWordRight,
        SelectWordLeft,
        SelectWordRight,
        MoveLineStart,
        MoveLineEnd,
        SelectLineStart,
        SelectLineEnd,
        MoveDocStart,
        MoveDocEnd,
        SelectDocStart,
        SelectDocEnd,
        PageUp,
        PageDown,
        SelectAll,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Newline,
        Tab,
        Undo,
        Redo,
        Copy,
        Cut,
        Paste,
        Save,
        Find,
        FindAndReplace,
        DeleteLine,
        DuplicateLine,
        MoveLineUp,
        MoveLineDown,
        FollowLink,
        ToggleBreakpoint,
        CompletionNext,
        CompletionPrev,
        ConfirmCompletion,
        CancelCompletion,
    ]
);

pub const KEY_CONTEXT: &str = "Editor";

/// Names of the notes in the open folder, for `[[` suggestions. The workspace
/// keeps it current.
#[derive(Default)]
pub struct NoteNames(pub std::sync::Arc<Vec<String>>);

impl gpui::Global for NoteNames {}

/// Every file of the open folder, for code links in notes: `[[src/main.rs#run]]`.
pub struct ProjectFiles {
    pub root: PathBuf,
    /// Relative, with `/`.
    pub files: std::sync::Arc<Vec<String>>,
}

impl gpui::Global for ProjectFiles {}

/// Code files bigger than this aren't read for `#symbol` suggestions.
const MAX_SYMBOL_FILE: u64 = 1024 * 1024;

/// `[[` suggestions under the cursor.
struct Completion {
    /// Where the typed name starts (just after `[[`), as a char index.
    start: usize,
    items: Vec<String>,
    selected: usize,
}

#[derive(Clone)]
pub enum EditorEvent {
    Saved(PathBuf),
    SaveFailed(String),
    /// Ctrl+click or F12 on a `[[wiki link]]` in a note.
    FollowLink(String),
}

impl EventEmitter<EditorEvent> for EditorView {}

pub struct EditorView {
    focus_handle: FocusHandle,
    state: EditorState,
    scroll: Point<Pixels>,
    /// Scroll the cursor into view on the next prepaint, when the layout is known.
    autoscroll: bool,
    selecting: bool,
    layout: Option<LayoutSnapshot>,
    syntax: Option<Syntax>,
    find_bar: Option<Entity<FindBar>>,
    search: SearchState,
    /// Focused and in the active window, as of the last render.
    focused: bool,
    /// The blinking cursor's phase; typing keeps it on for a moment.
    cursor_on: bool,
    last_input: Instant,
    _blink: Task<()>,
    /// Pending "after delay" autosave, replaced on every edit.
    autosave: Option<Task<()>>,
    /// The file at HEAD, for the git gutter; `None` outside git.
    git_base: Option<Arc<str>>,
    /// HEAD may have moved: read `git_base` again when this editor is next drawn.
    git_stale: bool,
    /// Changed lines, and the buffer version they're for.
    hunks: Vec<Hunk>,
    /// Buffer version and gutter setting the hunks were computed for.
    hunks_version: Option<(u64, bool)>,
    _hunks: Option<Task<()>>,
    _git_base: Option<Task<()>>,
    /// Shaped minimap lines, kept while the text and the scroll stay put.
    minimap: RefCell<Option<MinimapLines>>,
    completion: Option<Completion>,
    /// Inline blame for (line, buffer version); `None` inside while loading or on failure.
    blame: Option<((usize, u64), Option<reicod_workspace::git_cli::Blame>)>,
    _blame: Option<Task<()>>,
    /// A scrollbar thumb or the minimap being dragged.
    drag: Option<ScrollDrag>,
    /// Length in chars of the longest line, and the buffer version it's for.
    widest: (Option<u64>, usize),
    /// Where a smooth scroll is heading, and when the last frame of it was drawn.
    scroll_target: Option<Pixels>,
    last_frame: Instant,
}

/// Shaped lines and their numbers in the file.
type ShapedLines = Rc<[(usize, ShapedLine)]>;

/// Lines `first..last` of the minimap as drawn for `version` of the text.
struct MinimapLines {
    version: u64,
    first: usize,
    last: usize,
    theme: gpui::SharedString,
    font: gpui::SharedString,
    lines: ShapedLines,
}

/// How quickly a smooth scroll catches up: the gap halves about every this long.
const SMOOTH_SCROLL_HALF_LIFE: f32 = 0.035;

/// What the mouse drags when it grabs a scrollbar or the minimap.
#[derive(Clone, Copy)]
struct ScrollDrag {
    vertical: bool,
    start_mouse: Pixels,
    start_scroll: Pixels,
    /// Scroll distance per pixel the mouse moves.
    ratio: f32,
}

/// Where the scrollbars and the minimap were drawn, for the mouse.
#[derive(Clone, Copy, Default)]
struct Rails {
    vertical: Option<Rail>,
    horizontal: Option<Rail>,
    minimap: Option<MinimapRail>,
    max_scroll: Point<Pixels>,
}

#[derive(Clone, Copy)]
struct Rail {
    track: Bounds<Pixels>,
    thumb: Bounds<Pixels>,
    ratio: f32,
}

#[derive(Clone, Copy)]
struct MinimapRail {
    bounds: Bounds<Pixels>,
    /// How far the minimap itself is scrolled.
    offset: Pixels,
    line_height: Pixels,
    ratio: f32,
}

const SCROLLBAR_WIDTH: f32 = 10.;
const MINIMAP_WIDTH: f32 = 120.;
const MINIMAP_LINE: f32 = 3.6;
const MINIMAP_FONT: f32 = 2.4;
/// Chars per minimap line; the rest wouldn't fit anyway.
const MINIMAP_COLUMNS: usize = 120;
/// Narrower editors (a split, a small window) get no minimap.
const MINIMAP_MIN_EDITOR: f32 = 480.;

/// How long the cursor rests on a line before it is blamed.
const BLAME_DELAY: Duration = Duration::from_millis(400);

/// Files longer than this get no gutter: diffing them after every key isn't free.
const MAX_GUTTER_LINES: usize = 20_000;

const BLINK_INTERVAL: Duration = Duration::from_millis(530);

/// Find results, recomputed when the query or the text changes.
#[derive(Default)]
pub struct SearchState {
    query: SearchQuery,
    search: Option<Search>,
    pub matches: Vec<Range<usize>>,
    /// The match the cursor is on.
    pub active: Option<usize>,
    pub error: Option<String>,
    version: Option<u64>,
}

/// Last frame's layout, used for mouse hit-testing and IME candidate placement.
#[derive(Clone)]
struct LayoutSnapshot {
    /// Text area, excluding the gutter.
    text_bounds: Bounds<Pixels>,
    line_height: Pixels,
    scroll: Point<Pixels>,
    first_line: usize,
    lines: Vec<ShapedLine>,
    rails: Rails,
}

impl EditorView {
    pub fn new(buffer: Buffer, cx: &mut Context<Self>) -> Self {
        let language = buffer
            .path()
            .and_then(|path| crate::languages::registry(cx).for_path(path));
        let syntax = language.and_then(|language| {
            Syntax::new(language, &buffer)
                .inspect_err(|err| log::error!("{err}"))
                .ok()
        });
        // breakpoints and the stopped line live in a global
        cx.observe_global::<crate::debugger::DebugState>(|_, cx| cx.notify())
            .detach();
        // one cheap timer per editor; only the focused one repaints
        let blink = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(BLINK_INTERVAL).await;
            let alive = this.update(cx, |this, cx| {
                let blink = crate::settings::get(cx).editor.cursor_blink;
                let next = !blink || this.last_input.elapsed() < BLINK_INTERVAL || !this.cursor_on;
                if this.focused && next != this.cursor_on {
                    this.cursor_on = next;
                    cx.notify();
                } else if !this.focused {
                    this.cursor_on = true;
                }
            });
            if alive.is_err() {
                break;
            }
        });
        Self {
            syntax,
            focus_handle: cx.focus_handle(),
            state: EditorState::new(buffer),
            scroll: Point::default(),
            autoscroll: false,
            selecting: false,
            layout: None,
            find_bar: None,
            search: SearchState::default(),
            focused: false,
            cursor_on: true,
            last_input: Instant::now(),
            _blink: blink,
            autosave: None,
            git_base: None,
            git_stale: true,
            hunks: Vec::new(),
            hunks_version: None,
            _hunks: None,
            _git_base: None,
            minimap: RefCell::default(),
            completion: None,
            blame: None,
            _blame: None,
            drag: None,
            widest: (None, 0),
            scroll_target: None,
            last_frame: Instant::now(),
        }
    }

    /// A commit or a branch switch may have moved HEAD. Tabs in the background
    /// wait until they're shown, so many of them don't start git all at once.
    pub fn git_changed(&mut self, cx: &mut Context<Self>) {
        self.git_stale = true;
        cx.notify();
    }

    /// Reads the committed version of the file in the background.
    fn load_git_base(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.git_stale) {
            return;
        }
        let Some(path) = self.path() else { return };
        let base = cx.background_spawn(async move { reicod_workspace::git_cli::head_text(&path) });
        self._git_base = Some(cx.spawn(async move |this, cx| {
            let base = base.await.map(Arc::from);
            let _ = this.update(cx, |this, cx| {
                if this.git_base != base {
                    this.git_base = base;
                    this.hunks_version = None;
                    cx.notify();
                }
            });
        }));
    }

    /// Asks git who changed the cursor line once the cursor rests there.
    fn refresh_blame(&mut self, cx: &mut Context<Self>) {
        let on = crate::settings::get(cx).git.inline_blame;
        let Some(path) = self
            .path()
            .filter(|_| on && self.focused && self.git_base.is_some())
        else {
            self.blame = None;
            self._blame = None;
            return;
        };
        let buffer = self.state.buffer();
        let key = (buffer.char_to_line(self.state.cursor()), buffer.version());
        if self.blame.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        self.blame = Some((key, None));
        self._blame = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BLAME_DELAY).await;
            let Ok(text) = this.update(cx, |this, _| this.state.buffer().to_file_text()) else {
                return;
            };
            let blame = cx
                .background_spawn(async move {
                    reicod_workspace::git_cli::blame_line(&path, key.0, &text).ok()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.blame.as_ref().is_some_and(|(k, _)| *k == key) {
                    this.blame = Some((key, blame));
                    cx.notify();
                }
            });
        }));
    }

    /// "Senzuki, 3 days ago • Fix the parser", for the end of the cursor line.
    fn blame_text(&self) -> Option<String> {
        let ((line, version), blame) = self.blame.as_ref()?;
        let blame = blame.as_ref()?;
        let buffer = self.state.buffer();
        if *version != buffer.version() || *line != buffer.char_to_line(self.state.cursor()) {
            return None;
        }
        if blame.uncommitted {
            return Some(crate::i18n::t("Вы • не в коммите", "You • not committed yet").to_owned());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let summary: String = blame.summary.chars().take(80).collect();
        Some(format!(
            "{}, {} • {}",
            blame.author,
            relative_time(now - blame.time),
            summary
        ))
    }

    /// Recomputes the gutter in the background if the text changed since last
    /// time. The old marks stay until the new ones are ready.
    fn refresh_hunks(&mut self, cx: &mut Context<Self>) {
        let on = crate::settings::get(cx).git.gutter;
        let key = (self.state.buffer().version(), on);
        if self.hunks_version == Some(key) {
            return;
        }
        self.hunks_version = Some(key);
        let buffer = self.state.buffer();
        let base = self
            .git_base
            .clone()
            .filter(|_| on && buffer.len_lines() <= MAX_GUTTER_LINES);
        let Some(base) = base else {
            self.hunks.clear();
            self._hunks = None;
            return;
        };
        let rope = buffer.rope().clone();
        let hunks = cx.background_spawn(async move { diff::line_hunks(&base, &rope.to_string()) });
        self._hunks = Some(cx.spawn(async move |this, cx| {
            let hunks = hunks.await;
            let _ = this.update(cx, |this, cx| {
                if this.hunks_version == Some(key) && this.hunks != hunks {
                    this.hunks = hunks;
                    cx.notify();
                }
            });
        }));
    }

    /// Markdown files are notes: their `[[links]]` are clickable.
    pub fn is_note(&self) -> bool {
        self.path().is_some_and(|p| reicod_notes::is_note(&p))
    }

    /// The `[[link]]` under a character index, as its target.
    fn link_at(&self, idx: usize) -> Option<String> {
        let buffer = self.state.buffer();
        let line = buffer.char_to_line(idx);
        let col = idx - buffer.line_to_char(line);
        let text = buffer.line_text(line);
        let byte = char_to_byte(&text, col);
        reicod_notes::parse(&text)
            .links
            .into_iter()
            .find(|l| l.range.start <= byte && byte <= l.range.end)
            .map(|l| match l.heading {
                Some(heading) => format!("{}#{heading}", l.target),
                None => l.target,
            })
    }

    /// Names defined in the file a code link points to, for `#` suggestions.
    fn symbols_of(&self, file: &str, cx: &App) -> Vec<String> {
        let Some(project) = cx.try_global::<ProjectFiles>() else {
            return Vec::new();
        };
        let note_dir = self
            .path()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(|| project.root.clone());
        let Some(path) =
            reicod_notes::code::resolve(file, &project.root, &note_dir, &project.files)
        else {
            return Vec::new();
        };
        if std::fs::metadata(&path).map_or(true, |m| m.len() > MAX_SYMBOL_FILE) {
            return Vec::new();
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut names: Vec<String> = reicod_notes::code::symbols(&text)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.clone()));
        names
    }

    /// Opens, updates or closes the `[[` suggestions after an edit.
    fn refresh_completion(&mut self, cx: &App) {
        self.completion = None;
        if !self.is_note() {
            return;
        }
        let buffer = self.state.buffer();
        let cursor = self.state.cursor();
        let line_start = buffer.line_to_char(buffer.char_to_line(cursor));
        let before = buffer.slice_to_string(line_start..cursor);
        // `[[file.rs#` : the names defined in that file
        if let Some((offset, file, query)) = reicod_notes::complete::symbol_query(&before) {
            let names = self.symbols_of(file, cx);
            let items: Vec<String> =
                reicod_notes::complete::rank(query, names.iter().map(String::as_str), 8)
                    .into_iter()
                    .map(str::to_owned)
                    .collect();
            if !items.is_empty() {
                self.completion = Some(Completion {
                    start: line_start + before[..offset].chars().count(),
                    items,
                    selected: 0,
                });
            }
            return;
        }
        let Some((offset, query)) = reicod_notes::complete::link_query(&before) else {
            return;
        };
        let own = self
            .path()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()));
        let notes = cx
            .try_global::<NoteNames>()
            .map(|n| n.0.clone())
            .unwrap_or_default();
        // code files too, once the query is long enough to mean something
        let files = cx
            .try_global::<ProjectFiles>()
            .filter(|_| query.chars().count() >= 2)
            .map(|p| p.files.clone())
            .unwrap_or_default();
        let candidates = notes
            .iter()
            .map(String::as_str)
            .filter(|n| Some(*n) != own.as_deref())
            .chain(
                files
                    .iter()
                    .map(String::as_str)
                    .filter(|f| !reicod_notes::is_note(std::path::Path::new(f))),
            );
        let items: Vec<String> = reicod_notes::complete::rank(query, candidates, 8)
            .into_iter()
            .map(str::to_owned)
            .collect();
        if items.is_empty() {
            return;
        }
        self.completion = Some(Completion {
            start: line_start + before[..offset].chars().count(),
            items,
            selected: 0,
        });
    }

    fn completion_next(&mut self, _: &CompletionNext, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.completion {
            c.selected = (c.selected + 1) % c.items.len();
            cx.notify();
        }
    }

    fn completion_prev(&mut self, _: &CompletionPrev, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.completion {
            c.selected = (c.selected + c.items.len() - 1) % c.items.len();
            cx.notify();
        }
    }

    fn cancel_completion(&mut self, _: &CancelCompletion, _: &mut Window, cx: &mut Context<Self>) {
        self.completion = None;
        cx.notify();
    }

    fn confirm_completion(
        &mut self,
        _: &ConfirmCompletion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = self.completion.as_ref().map_or(0, |c| c.selected);
        self.complete_with(selected, window, cx);
    }

    /// Puts the suggestion in place of the typed name and closes the link.
    fn complete_with(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(completion) = self.completion.take() else {
            return;
        };
        let Some(name) = completion.items.get(ix) else {
            return;
        };
        let cursor = self.state.cursor();
        let buffer = self.state.buffer();
        let closed = buffer.slice_to_string(cursor..(cursor + 2).min(buffer.len_chars())) == "]]";
        let text = if closed {
            name.clone()
        } else {
            format!("{name}]]")
        };
        let start = completion.start;
        self.update_state(window, cx, |s| {
            s.set_cursor(start, false);
            s.set_cursor(cursor, true);
            s.replace_text_in_range(None, &text);
            if closed {
                let at = s.cursor() + 2;
                s.set_cursor(at, false);
            }
        });
        self.completion = None;
    }

    fn toggle_breakpoint(&mut self, _: &ToggleBreakpoint, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.path() {
            let line = self.state.buffer().char_to_line(self.state.cursor());
            crate::debugger::toggle_breakpoint(path, line, cx);
        }
    }

    fn follow_link(&mut self, _: &FollowLink, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_note() {
            return;
        }
        let cursor = self.state.selection().head;
        if let Some(target) = self.link_at(cursor) {
            cx.emit(EditorEvent::FollowLink(target));
        }
    }

    /// Puts the cursor at the start of a 0-based line and scrolls to it.
    pub fn go_to_line(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let buffer = self.state.buffer();
        let line = line.min(buffer.len_lines().saturating_sub(1));
        let pos = buffer.line_to_char(line);
        self.update_state(window, cx, |s| s.select_range(pos..pos));
        // off screen: glide there and put the line a third of the way down
        if let Some(layout) = &self.layout {
            let top = layout.line_height * line as f32;
            let visible = layout.text_bounds.size.height;
            let scroll = self.scroll_target.unwrap_or(self.scroll.y);
            self.autoscroll = false;
            if top < scroll || top + layout.line_height > scroll + visible {
                self.smooth_scroll_to(top - visible / 3.);
            }
        }
    }

    /// Starts gliding to `y`; frames move toward it until it's reached.
    fn smooth_scroll_to(&mut self, y: Pixels) {
        let max = self
            .layout
            .as_ref()
            .map(|l| l.rails.max_scroll.y)
            .unwrap_or_default();
        if self.scroll_target.is_none() {
            self.last_frame = Instant::now();
        }
        self.scroll_target = Some(y.clamp(px(0.), max));
    }

    /// Autosave applies only to files on disk with unsaved changes.
    fn can_autosave(&self) -> bool {
        self.is_dirty() && self.path().is_some()
    }

    fn schedule_autosave(&mut self, cx: &mut Context<Self>) {
        let general = &crate::settings::get(cx).general;
        if general.autosave != Autosave::AfterDelay {
            return;
        }
        let delay = Duration::from_millis(general.autosave_delay_ms);
        self.autosave = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if this.can_autosave() {
                    this.save_and_notify(cx);
                }
            });
        }));
    }

    /// Re-reads the file if there's nothing unsaved to lose (e.g. after a branch switch).
    pub fn reload_if_clean(&mut self, cx: &mut Context<Self>) {
        if self.is_dirty() {
            return;
        }
        let Ok(buffer) = self.state.buffer().reopen() else {
            return;
        };
        if buffer.rope() == self.state.buffer().rope() {
            return;
        }
        let cursor = self.state.cursor().min(buffer.len_chars());
        self.syntax = self
            .syntax
            .as_ref()
            .and_then(|s| Syntax::new(s.language().clone(), &buffer).ok());
        self.state = EditorState::new(buffer);
        self.state.set_cursor(cursor, false);
        // a branch switch changes what HEAD is
        self.git_changed(cx);
    }

    pub fn search_state(&self) -> &SearchState {
        &self.search
    }

    pub fn set_search_query(&mut self, query: SearchQuery, cx: &mut Context<Self>) {
        if query == self.search.query && self.search.version.is_some() {
            return;
        }
        match query.build() {
            Ok(search) => {
                self.search.search = search;
                self.search.error = None;
            }
            Err(err) => {
                self.search.search = None;
                self.search.error = Some(err.to_string());
            }
        }
        self.search.query = query;
        self.search.version = None;
        self.refresh_search();
        cx.notify();
    }

    fn refresh_search(&mut self) {
        let version = self.state.buffer().version();
        if self.search.version == Some(version) {
            return;
        }
        self.search.version = Some(version);
        self.search.matches = match (&self.search.search, self.find_bar.is_some()) {
            (Some(search), true) => search.find_all(self.state.buffer().rope()),
            _ => Vec::new(),
        };
        self.update_active_match();
    }

    fn update_active_match(&mut self) {
        let selection = self.state.selection().range();
        self.search.active = self.search.matches.iter().position(|m| *m == selection);
    }

    /// Selects the next (or previous) match from the cursor. With `from_start`
    /// it searches from the selection start, so typing keeps the current match.
    pub fn select_match(
        &mut self,
        forward: bool,
        from_start: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_search();
        let wrap = crate::settings::get(cx).search.wrap;
        let selection = self.state.selection().range();
        let ix = if forward {
            let from = if from_start {
                selection.start
            } else {
                selection.end.max(selection.start + 1)
            };
            search::next_match(&self.search.matches, from, wrap)
        } else {
            search::prev_match(&self.search.matches, selection.start, wrap)
        };
        if let Some(ix) = ix {
            let range = self.search.matches[ix].clone();
            self.update_state(window, cx, |s| s.select_range(range));
            self.search.active = Some(ix);
        }
    }

    /// Replaces the current match (if the cursor is on one) and moves to the next.
    pub fn replace_next(
        &mut self,
        replace_with: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.refresh_search();
        self.update_active_match();
        if let (Some(ix), Some(search)) = (self.search.active, self.search.search.clone()) {
            let range = self.search.matches[ix].clone();
            let matched = self.state.buffer().slice_to_string(range.clone());
            let text = search.replacement(&matched, replace_with);
            self.update_state(window, cx, |s| s.replace_ranges(&[(range, text)]));
            self.refresh_search();
        }
        self.select_match(true, true, window, cx);
    }

    pub fn replace_all(
        &mut self,
        replace_with: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        self.refresh_search();
        let Some(search) = self.search.search.clone() else {
            return 0;
        };
        let buffer = self.state.buffer();
        let edits: Vec<_> = self
            .search
            .matches
            .iter()
            .map(|range| {
                let matched = buffer.slice_to_string(range.clone());
                (range.clone(), search.replacement(&matched, replace_with))
            })
            .collect();
        let count = edits.len();
        if count > 0 {
            self.update_state(window, cx, |s| s.replace_ranges(&edits));
            self.refresh_search();
        }
        count
    }

    fn deploy_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.state.selected_text();
        let prefill = (!selected.is_empty() && !selected.contains('\n')).then_some(selected);
        let editor = cx.entity().downgrade();
        let bar = self
            .find_bar
            .get_or_insert_with(|| cx.new(|cx| FindBar::new(editor, window, cx)))
            .clone();
        bar.update(cx, |bar, cx| bar.show(prefill, replace, window, cx));
        let query = bar.read(cx).query(cx);
        self.search.version = None;
        self.set_search_query(query, cx);
        self.select_match(true, true, window, cx);
        cx.notify();
    }

    fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        self.deploy_find(false, window, cx);
    }

    fn find_and_replace(
        &mut self,
        _: &FindAndReplace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.deploy_find(true, window, cx);
    }

    pub fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_bar.take().is_some() {
            self.search.matches.clear();
            self.search.active = None;
            self.search.version = None;
            self.focus_handle.focus(window, cx);
            cx.notify();
        }
    }

    pub fn state(&self) -> &EditorState {
        &self.state
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.state.buffer().path().map(|p| p.to_path_buf())
    }

    pub fn language_name(&self) -> Option<&str> {
        self.syntax.as_ref().map(|s| s.language().name())
    }

    pub fn is_dirty(&self) -> bool {
        self.state.buffer().is_dirty()
    }

    /// Applies `f`, then autoscrolls, notifies the platform input and redraws.
    fn update_state(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut EditorState),
    ) {
        let version_before = self.state.buffer().version();
        let cursor_before = self.state.cursor();
        f(&mut self.state);
        if version_before != self.state.buffer().version() {
            self.refresh_completion(cx);
        } else if cursor_before != self.state.cursor() {
            self.completion = None;
        }
        self.autoscroll = true;
        self.cursor_on = true;
        self.last_input = Instant::now();
        if version_before != self.state.buffer().version() {
            window.notify_text_input_changed(&self.focus_handle);
            self.schedule_autosave(cx);
        } else {
            window.notify_text_selection_changed(&self.focus_handle);
        }
        cx.notify();
    }

    fn page_lines(&self) -> isize {
        self.layout
            .as_ref()
            .map(|l| (l.text_bounds.size.height / l.line_height).floor() as isize - 1)
            .unwrap_or(20)
            .max(1)
    }

    fn index_for_point(&self, position: Point<Pixels>) -> usize {
        let Some(layout) = &self.layout else {
            return self.state.cursor();
        };
        let buffer = self.state.buffer();
        let y = position.y - layout.text_bounds.top() + layout.scroll.y;
        if y < px(0.) {
            return 0;
        }
        let line = (y / layout.line_height).floor() as usize;
        if line >= buffer.len_lines() {
            return buffer.len_chars();
        }
        let line_start = buffer.line_to_char(line);
        let x = position.x - layout.text_bounds.left() + layout.scroll.x;
        let col = match layout.lines.get(line.wrapping_sub(layout.first_line)) {
            Some(shaped) if x > px(0.) => {
                let byte = shaped.closest_index_for_x(x);
                byte_to_char(&shaped.text, byte)
            }
            Some(_) => 0,
            None => buffer.line_len(line),
        };
        line_start + col.min(buffer.line_len(line))
    }

    /// Window-space bounds of the char at `idx` (for the IME candidate window).
    fn bounds_for_index(&self, idx: usize) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let buffer = self.state.buffer();
        let line = buffer.char_to_line(idx);
        let col = idx - buffer.line_to_char(line);
        let shaped = layout.lines.get(line.checked_sub(layout.first_line)?)?;
        let x = shaped.x_for_index(char_to_byte(&shaped.text, col));
        let origin = point(
            layout.text_bounds.left() + x - layout.scroll.x,
            layout.text_bounds.top() + layout.line_height * line as f32 - layout.scroll.y,
        );
        Some(Bounds::new(origin, size(px(2.), layout.line_height)))
    }

    fn save(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        self.save_and_notify(cx);
    }

    /// Saves and reports the result through `EditorEvent`.
    pub fn save_and_notify(&mut self, cx: &mut Context<Self>) -> bool {
        let saved = match self.state.buffer_mut().save() {
            Ok(()) => {
                if let Some(path) = self.path() {
                    cx.emit(EditorEvent::Saved(path));
                }
                true
            }
            Err(err) => {
                cx.emit(EditorEvent::SaveFailed(err.to_string()));
                false
            }
        };
        cx.notify();
        saved
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        if event.click_count == 1 {
            if let Some(drag) = self.start_drag(event.position) {
                self.drag = Some(drag);
                cx.notify();
                return;
            }
        }
        let idx = self.index_for_point(event.position);
        // a click on the line numbers sets or clears a breakpoint
        let in_gutter = self
            .layout
            .as_ref()
            .is_some_and(|l| event.position.x < l.text_bounds.left() - px(TEXT_PADDING_LEFT));
        if in_gutter && event.click_count == 1 {
            if let Some(path) = self.path() {
                let line = self.state.buffer().char_to_line(idx);
                crate::debugger::toggle_breakpoint(path, line, cx);
                return;
            }
        }
        if event.modifiers.secondary(cx) && event.click_count == 1 && self.is_note() {
            if let Some(target) = self.link_at(idx) {
                cx.emit(EditorEvent::FollowLink(target));
                return;
            }
        }
        self.update_state(window, cx, |s| match event.click_count {
            2 => s.select_word_at(idx),
            3 => s.select_line_at(idx),
            _ => s.set_cursor(idx, event.modifiers.shift),
        });
        self.selecting = event.click_count == 1;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(drag) = self.drag {
            if event.pressed_button == Some(MouseButton::Left) {
                let mouse = if drag.vertical {
                    event.position.y
                } else {
                    event.position.x
                };
                self.scroll_to(
                    drag.vertical,
                    drag.start_scroll + (mouse - drag.start_mouse) * drag.ratio,
                );
                cx.notify();
            }
            return;
        }
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let idx = self.index_for_point(event.position);
            self.update_state(window, cx, |s| s.set_cursor(idx, true));
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.selecting = false;
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    /// A press on a scrollbar or the minimap: jump there, then follow the mouse.
    fn start_drag(&mut self, pos: Point<Pixels>) -> Option<ScrollDrag> {
        let layout = self.layout.as_ref()?;
        let (rails, line_height) = (layout.rails, layout.line_height);
        let visible = layout.text_bounds.size.height;
        for (vertical, rail) in [(true, rails.vertical), (false, rails.horizontal)] {
            let Some(rail) = rail else { continue };
            if !rail.track.contains(&pos) {
                continue;
            }
            let (mouse, track_start, thumb_start, thumb_len) = if vertical {
                (
                    pos.y,
                    rail.track.top(),
                    rail.thumb.top(),
                    rail.thumb.size.height,
                )
            } else {
                (
                    pos.x,
                    rail.track.left(),
                    rail.thumb.left(),
                    rail.thumb.size.width,
                )
            };
            // beside the thumb: glide there first; a drag takes over from where it lands
            let mut start_scroll = if vertical {
                self.scroll.y
            } else {
                self.scroll.x
            };
            if mouse < thumb_start || mouse > thumb_start + thumb_len {
                let target = (mouse - track_start - thumb_len / 2.) * rail.ratio;
                if vertical {
                    self.smooth_scroll_to(target);
                    start_scroll = self.scroll_target.unwrap_or(target);
                } else {
                    self.scroll_to(false, target);
                    start_scroll = self.scroll.x;
                }
            }
            return Some(ScrollDrag {
                vertical,
                start_mouse: mouse,
                start_scroll,
                ratio: rail.ratio,
            });
        }
        let map = rails.minimap?;
        if !map.bounds.contains(&pos) {
            return None;
        }
        // glide to the clicked line, centered
        let line = (pos.y - map.bounds.top() + map.offset) / map.line_height;
        self.smooth_scroll_to(line_height * line - visible / 2.);
        Some(ScrollDrag {
            vertical: true,
            start_mouse: pos.y,
            start_scroll: self.scroll_target.unwrap_or(self.scroll.y),
            ratio: map.ratio,
        })
    }

    fn scroll_to(&mut self, vertical: bool, value: Pixels) {
        let max = self
            .layout
            .as_ref()
            .map(|l| l.rails.max_scroll)
            .unwrap_or_default();
        if vertical {
            self.scroll.y = value.clamp(px(0.), max.y);
            self.scroll_target = None;
        } else {
            self.scroll.x = value.clamp(px(0.), max.x);
        }
        self.autoscroll = false;
    }

    fn refresh_widest(&mut self) {
        let buffer = self.state.buffer();
        let version = buffer.version();
        if self.widest.0 != Some(version) {
            // walking the rope beats looking every line up by its number
            let widest = buffer
                .rope()
                .lines()
                .map(|line| {
                    let len = line.len_chars();
                    len - usize::from(len > 0 && line.char(len - 1) == '\n')
                })
                .max()
                .unwrap_or(0);
            self.widest = (Some(version), widest);
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = self
            .layout
            .as_ref()
            .map(|l| l.line_height)
            .unwrap_or(px(20.));
        let wheel = matches!(event.delta, gpui::ScrollDelta::Lines(_));
        let mut delta = event.delta.pixel_delta(line_height);
        // shift+wheel scrolls horizontally; Windows doesn't do it for us
        if event.modifiers.shift && delta.x == px(0.) {
            delta = point(delta.y, px(0.));
        }
        let lines = self.state.buffer().len_lines();
        let max_y = if crate::settings::get(cx).editor.scroll_beyond_last_line {
            line_height * lines.saturating_sub(1) as f32
        } else {
            let visible = self
                .layout
                .as_ref()
                .map(|l| l.text_bounds.size.height)
                .unwrap_or_default();
            (line_height * lines as f32 - visible).max(px(0.))
        };
        if wheel && delta.y != px(0.) {
            // a mouse wheel moves in steps of lines: glide between them
            let from = self.scroll_target.unwrap_or(self.scroll.y);
            if self.scroll_target.is_none() {
                self.last_frame = Instant::now();
            }
            self.scroll_target = Some((from - delta.y).clamp(px(0.), max_y));
        } else {
            self.scroll.y = (self.scroll.y - delta.y).clamp(px(0.), max_y);
            self.scroll_target = None;
        }
        let max_x = self
            .layout
            .as_ref()
            .map(|l| l.rails.max_scroll.x)
            .unwrap_or_default()
            .max(self.scroll.x);
        self.scroll.x = (self.scroll.x - delta.x).clamp(px(0.), max_x);
        self.autoscroll = false;
        cx.notify();
    }
}

// Action handlers that just forward to `EditorState`.

macro_rules! state_actions {
    ($($method:ident: $action:ty => |$s:ident| $body:expr;)*) => {
        impl EditorView {
            $(
                fn $method(&mut self, _: &$action, window: &mut Window, cx: &mut Context<Self>) {
                    self.update_state(window, cx, |$s| { $body; });
                }
            )*
        }
    };
}

state_actions! {
    move_left: MoveLeft => |s| s.move_left(false);
    move_right: MoveRight => |s| s.move_right(false);
    move_up: MoveUp => |s| s.move_up(false);
    move_down: MoveDown => |s| s.move_down(false);
    select_left: SelectLeft => |s| s.move_left(true);
    select_right: SelectRight => |s| s.move_right(true);
    select_up: SelectUp => |s| s.move_up(true);
    select_down: SelectDown => |s| s.move_down(true);
    move_word_left: MoveWordLeft => |s| s.move_word_left(false);
    move_word_right: MoveWordRight => |s| s.move_word_right(false);
    select_word_left: SelectWordLeft => |s| s.move_word_left(true);
    select_word_right: SelectWordRight => |s| s.move_word_right(true);
    move_line_start: MoveLineStart => |s| s.move_line_start(false);
    move_line_end: MoveLineEnd => |s| s.move_line_end(false);
    select_line_start: SelectLineStart => |s| s.move_line_start(true);
    select_line_end: SelectLineEnd => |s| s.move_line_end(true);
    move_doc_start: MoveDocStart => |s| s.move_doc_start(false);
    move_doc_end: MoveDocEnd => |s| s.move_doc_end(false);
    select_doc_start: SelectDocStart => |s| s.move_doc_start(true);
    select_doc_end: SelectDocEnd => |s| s.move_doc_end(true);
    select_all: SelectAll => |s| s.select_all();
    backspace: Backspace => |s| s.backspace();
    delete: Delete => |s| s.delete_forward();
    delete_word_left: DeleteWordLeft => |s| s.delete_word_left();
    delete_word_right: DeleteWordRight => |s| s.delete_word_right();
    newline: Newline => |s| s.newline();
    tab: Tab => |s| s.insert_tab();
    undo: Undo => |s| s.undo();
    redo: Redo => |s| s.redo();
    delete_line: DeleteLine => |s| s.delete_line();
    duplicate_line: DuplicateLine => |s| s.duplicate_line();
    move_line_up: MoveLineUp => |s| s.move_lines_up();
    move_line_down: MoveLineDown => |s| s.move_lines_down();
}

impl EditorView {
    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.page_lines();
        self.update_state(window, cx, |s| s.move_vertical(-n, false));
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.page_lines();
        self.update_state(window, cx, |s| s.move_vertical(n, false));
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let text = if self.state.selection().is_empty() {
            // no selection: copy the whole line
            let (line, _) = self.state.cursor_point();
            format!("{}\n", self.state.buffer().line_text(line))
        } else {
            self.state.selected_text()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = String::new();
        self.update_state(window, cx, |s| text = s.cut());
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.update_state(window, cx, |s| s.insert(&text));
        }
    }
}

// Platform input. Ranges here are UTF-16 offsets.

impl EntityInputHandler for EditorView {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let buffer = self.state.buffer();
        let range = buffer.range_from_utf16(&range_utf16);
        adjusted_range.replace(buffer.range_to_utf16(&range));
        Some(buffer.slice_to_string(range))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.state.selection();
        Some(UTF16Selection {
            range: self.state.buffer().range_to_utf16(&sel.range()),
            reversed: sel.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.state
            .marked_range()
            .map(|r| self.state.buffer().range_to_utf16(&r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_state(window, cx, |s| s.unmark_text());
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16.map(|r| self.state.buffer().range_from_utf16(&r));
        self.update_state(window, cx, |s| s.replace_text_in_range(range, text));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16.map(|r| self.state.buffer().range_from_utf16(&r));
        // relative to the start of new_text, in UTF-16
        let selected = new_selected_range_utf16
            .map(|r| utf16_to_char_in(new_text, r.start)..utf16_to_char_in(new_text, r.end));
        self.update_state(window, cx, |s| {
            s.replace_and_mark_text_in_range(range, new_text, selected)
        });
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let start = self.state.buffer().utf16_to_char(range_utf16.start);
        self.bounds_for_index(start)
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let idx = self.index_for_point(point);
        Some(self.state.buffer().char_to_utf16(idx))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.state.buffer().range_from_utf16(&range_utf16);
        self.update_state(window, cx, |s| {
            s.set_cursor(range.start, false);
            s.set_cursor(range.end, true);
        });
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let buffer = self.state.buffer();
        Some(buffer.char_to_utf16(buffer.len_chars()))
    }
}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window) && window.is_window_active();
        if self.focused
            && !focused
            && crate::settings::get(cx).general.autosave == Autosave::OnFocusChange
            && self.can_autosave()
        {
            // not in the middle of rendering
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.can_autosave() {
                        this.save_and_notify(cx);
                    }
                });
            })
            .detach();
        }
        self.focused = focused;
        self.load_git_base(cx);
        self.refresh_hunks(cx);
        self.refresh_blame(cx);
        self.refresh_widest();
        if let Some(syntax) = &mut self.syntax {
            syntax.sync(self.state.buffer());
        }
        let tab_size = crate::settings::get(cx).tab_size(self.language_name());
        self.state.set_tab_size(tab_size);
        self.refresh_search();
        let theme = theme(cx);
        let editor = gpui::div()
            .id("editor")
            .key_context(if self.completion.is_some() {
                const BOTH: &str = "Editor completing";
                BOTH
            } else {
                KEY_CONTEXT
            })
            .on_action(cx.listener(Self::completion_next))
            .on_action(cx.listener(Self::completion_prev))
            .on_action(cx.listener(Self::confirm_completion))
            .on_action(cx.listener(Self::cancel_completion))
            .track_focus(&self.focus_handle)
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(theme.editor_background)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::move_left))
            .on_action(cx.listener(Self::move_right))
            .on_action(cx.listener(Self::move_up))
            .on_action(cx.listener(Self::move_down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::move_word_left))
            .on_action(cx.listener(Self::move_word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::move_line_start))
            .on_action(cx.listener(Self::move_line_end))
            .on_action(cx.listener(Self::select_line_start))
            .on_action(cx.listener(Self::select_line_end))
            .on_action(cx.listener(Self::move_doc_start))
            .on_action(cx.listener(Self::move_doc_end))
            .on_action(cx.listener(Self::select_doc_start))
            .on_action(cx.listener(Self::select_doc_end))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::newline))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::delete_line))
            .on_action(cx.listener(Self::duplicate_line))
            .on_action(cx.listener(Self::move_line_up))
            .on_action(cx.listener(Self::move_line_down))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::save))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(EditorElement {
                editor: cx.entity(),
            });
        let popup = self.render_completion(cx);
        // find actions sit here so Ctrl+F/H work from the find bar too
        gpui::div()
            .children(popup)
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::find_and_replace))
            .on_action(cx.listener(Self::follow_link))
            .on_action(cx.listener(Self::toggle_breakpoint))
            .size_full()
            .flex()
            .flex_col()
            .children(self.find_bar.clone())
            .child(editor)
    }
}

impl EditorView {
    /// The `[[` suggestions, just under where the name starts.
    fn render_completion(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let completion = self.completion.as_ref()?;
        let at = self.bounds_for_index(completion.start)?;
        let theme = theme(cx);
        let mut list = gpui::div()
            .min_w(px(220.))
            .max_w(px(420.))
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.panel_background)
            .shadow_md()
            .text_sm()
            .flex()
            .flex_col();
        for (ix, name) in completion.items.iter().enumerate() {
            let selected = ix == completion.selected;
            list = list.child(
                gpui::div()
                    .id(ElementId::NamedInteger("note-suggestion".into(), ix as u64))
                    .px_3()
                    .py_0p5()
                    .flex()
                    .gap_2()
                    .when(selected, |el| el.bg(theme.element_selected))
                    .hover(|el| el.bg(theme.element_hover))
                    .child(gpui::div().text_color(theme.text_muted).child("↗"))
                    .child(gpui::div().text_color(theme.text).child(name.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.complete_with(ix, window, cx);
                        }),
                    ),
            );
        }
        Some(
            gpui::deferred(
                gpui::anchored()
                    .position(point(at.left() - px(12.), at.bottom() + px(2.)))
                    .snap_to_window()
                    .child(crate::anim::appear(list, "note-suggestions")),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// "just now", "5 minutes ago", "3 days ago", "2 years ago".
fn relative_time(secs: i64) -> String {
    use crate::i18n::{lang, plural, Lang};
    let secs = secs.max(0);
    let (n, unit) = match secs {
        0..60 => return crate::i18n::t("только что", "just now").to_owned(),
        60..3600 => (secs / 60, 0),
        3600..86_400 => (secs / 3600, 1),
        86_400..2_592_000 => (secs / 86_400, 2),
        2_592_000..31_536_000 => (secs / 2_592_000, 3),
        _ => (secs / 31_536_000, 4),
    };
    match lang() {
        Lang::Ru => {
            let forms = [
                ["минуту", "минуты", "минут"],
                ["час", "часа", "часов"],
                ["день", "дня", "дней"],
                ["месяц", "месяца", "месяцев"],
                ["год", "года", "лет"],
            ][unit];
            format!("{n} {} назад", plural(n, forms))
        }
        Lang::Uk => {
            let forms = [
                ["хвилину", "хвилини", "хвилин"],
                ["годину", "години", "годин"],
                ["день", "дні", "днів"],
                ["місяць", "місяці", "місяців"],
                ["рік", "роки", "років"],
            ][unit];
            format!("{n} {} тому", plural(n, forms))
        }
        Lang::En => {
            let word = ["minute", "hour", "day", "month", "year"][unit];
            format!("{n} {word}{} ago", if n == 1 { "" } else { "s" })
        }
    }
}
