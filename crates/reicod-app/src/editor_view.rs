//! Представление редактора: связывает `EditorState` (ядро) с GPUI.
//!
//! Устройство:
//! - `EditorView` — *entity* (состояние, живущее в GPUI): ядро редактора, прокрутка,
//!   снимок последней раскладки строк. Обрабатывает действия (actions) и мышь.
//! - `EditorElement` — низкоуровневый *element*: каждый кадр раскладывает только
//!   **видимые** строки (`prepaint`) и рисует их (`paint`). Поэтому файл в 100 000 строк
//!   рисуется так же быстро, как файл в 100.
//! - `EntityInputHandler` — мост к системному вводу: через него приходит набранный текст,
//!   включая IME (китайский, японский, корейский), мёртвые клавиши и эмодзи-панель.
//!   Обычные символы (в том числе кириллица) приходят **не** как key-событие, а через
//!   `replace_text_in_range` — поэтому раскладка клавиатуры не важна.

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    actions, fill, font, point, prelude::*, px, size, App, Bounds, ClipboardItem, ContentMask,
    Context, CursorStyle, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, GlobalElementId, Hsla, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollEvent, ShapedLine, Style,
    TextRun, UTF16Selection, UnderlineStyle, Window,
};
use reicod_editor::{Buffer, EditorState};
use reicod_ui::theme;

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
    ]
);

/// Контекст клавиш: привязки с этим контекстом работают, только когда фокус в редакторе.
pub const KEY_CONTEXT: &str = "Editor";

pub enum EditorEvent {
    Saved(PathBuf),
    SaveFailed(String),
}

impl EventEmitter<EditorEvent> for EditorView {}

pub struct EditorView {
    focus_handle: FocusHandle,
    state: EditorState,
    scroll: Point<Pixels>,
    /// Попросили «докрутить до курсора» — выполнится в ближайшем prepaint,
    /// когда точно известны размеры области и раскладка строк.
    autoscroll: bool,
    /// Идёт выделение мышью (кнопка зажата).
    selecting: bool,
    layout: Option<LayoutSnapshot>,
}

/// Что было нарисовано в прошлом кадре: нужно, чтобы переводить координаты мыши
/// в позицию в тексте и отдавать IME прямоугольник курсора.
#[derive(Clone)]
struct LayoutSnapshot {
    /// Область текста (без колонки номеров строк).
    text_bounds: Bounds<Pixels>,
    line_height: Pixels,
    scroll: Point<Pixels>,
    first_line: usize,
    lines: Vec<ShapedLine>,
}

impl EditorView {
    pub fn new(buffer: Buffer, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            state: EditorState::new(buffer),
            scroll: Point::default(),
            autoscroll: false,
            selecting: false,
            layout: None,
        }
    }

    pub fn state(&self) -> &EditorState {
        &self.state
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.state.buffer().path().map(|p| p.to_path_buf())
    }

    pub fn is_dirty(&self) -> bool {
        self.state.buffer().is_dirty()
    }

    // ------------------------------------------------------------------
    // Хелперы
    // ------------------------------------------------------------------

    /// Применить операцию к ядру, затем: докрутить до курсора, сообщить системному
    /// вводу (IME), что текст/выделение изменились, и перерисовать.
    fn update_state(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut EditorState),
    ) {
        let version_before = self.state.buffer().version();
        f(&mut self.state);
        self.autoscroll = true;
        if version_before != self.state.buffer().version() {
            window.notify_text_input_changed(&self.focus_handle);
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

    /// Позиция в тексте (индекс символа) под точкой окна.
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

    /// Прямоугольник символа `idx` в координатах окна (для IME-окошка кандидатов).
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

    // ------------------------------------------------------------------
    // Сохранение
    // ------------------------------------------------------------------

    /// Сохранить без событий (используется диалогом «Сохранить изменения?»).
    pub fn save_now(&mut self) -> Result<(), reicod_editor::BufferError> {
        self.state.buffer_mut().save()
    }

    fn save(&mut self, _: &Save, _: &mut Window, cx: &mut Context<Self>) {
        match self.state.buffer_mut().save() {
            Ok(()) => {
                if let Some(path) = self.path() {
                    cx.emit(EditorEvent::Saved(path));
                }
            }
            Err(err) => cx.emit(EditorEvent::SaveFailed(err.to_string())),
        }
        cx.notify();
    }

    // ------------------------------------------------------------------
    // Мышь и прокрутка
    // ------------------------------------------------------------------

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let idx = self.index_for_point(event.position);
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
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let idx = self.index_for_point(event.position);
            self.update_state(window, cx, |s| s.set_cursor(idx, true));
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.selecting = false;
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line_height = self
            .layout
            .as_ref()
            .map(|l| l.line_height)
            .unwrap_or(px(20.));
        let mut delta = event.delta.pixel_delta(line_height);
        // Shift + колесо — горизонтальная прокрутка (Windows не делает это за нас).
        if event.modifiers.shift && delta.x == px(0.) {
            delta = point(delta.y, px(0.));
        }
        let max_y = line_height * (self.state.buffer().len_lines().saturating_sub(1)) as f32;
        self.scroll.y = (self.scroll.y - delta.y).clamp(px(0.), max_y);
        self.scroll.x = (self.scroll.x - delta.x).max(px(0.));
        self.autoscroll = false;
        cx.notify();
    }
}

// ----------------------------------------------------------------------
// Обработчики действий. Макрос генерирует однотипные методы `fn name(&mut self, &Action, ...)`.
// Макросы в Rust (`macro_rules!`) раскрываются во время компиляции — это не текстовая
// подстановка, как в C, а работа с синтаксическим деревом.
// ----------------------------------------------------------------------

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
            // Без выделения копируем всю строку — как в VS Code и Zed.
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

// ----------------------------------------------------------------------
// Системный ввод / IME. Все диапазоны здесь — в UTF-16 code units (так устроены
// API Windows/macOS), а ядро работает с индексами символов: конвертируем на границе.
// ----------------------------------------------------------------------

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
        // Выделение внутри нового текста приходит в UTF-16 относительно его начала.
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        gpui::div()
            .id("editor")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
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
            })
    }
}

// ----------------------------------------------------------------------
// Element: раскладка и отрисовка видимых строк
// ----------------------------------------------------------------------

struct EditorElement {
    editor: Entity<EditorView>,
}

struct PrepaintState {
    line_height: Pixels,
    text_bounds: Bounds<Pixels>,
    scroll: Point<Pixels>,
    first_line: usize,
    lines: Vec<ShapedLine>,
    line_numbers: Vec<(ShapedLine, Pixels)>,
    selections: Vec<PaintQuad>,
    active_line: Option<PaintQuad>,
    cursor: Option<PaintQuad>,
}

const GUTTER_PADDING: f32 = 16.;
const TEXT_PADDING_LEFT: f32 = 8.;

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.).into();
        style.size.height = gpui::relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let theme = theme(cx).clone();
        let editor = self.editor.read(cx);
        let state = &editor.state;
        let buffer = state.buffer();
        let focused = editor.focus_handle.is_focused(window);

        let font_size = px(theme.buffer_font_size);
        let line_height = (font_size * theme.buffer_line_height).round();
        let buffer_font = font(theme.buffer_font_family.clone());
        let text_system = window.text_system().clone();
        let run = |len: usize, color: Hsla| TextRun {
            len,
            font: buffer_font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };

        // Ширина колонки номеров строк: по числу цифр в последнем номере (минимум 3).
        let digits = buffer.len_lines().to_string().len().max(3);
        let digit_width = text_system
            .shape_line("0".into(), font_size, &[run(1, theme.line_number)], None)
            .width;
        let gutter_width = digit_width * digits as f32 + px(GUTTER_PADDING * 2.);
        let text_bounds = Bounds::from_corners(
            point(
                bounds.left() + gutter_width + px(TEXT_PADDING_LEFT),
                bounds.top(),
            ),
            bounds.bottom_right(),
        );

        let (cursor_line, cursor_col) = state.cursor_point();
        let mut scroll = editor.scroll;
        let total_lines = buffer.len_lines();

        // Вертикальная автопрокрутка: держим курсор в видимой области.
        if editor.autoscroll {
            let cursor_top = line_height * cursor_line as f32;
            let visible = text_bounds.size.height;
            if cursor_top < scroll.y {
                scroll.y = cursor_top;
            } else if cursor_top + line_height > scroll.y + visible {
                scroll.y = cursor_top + line_height - visible;
            }
        }
        let max_scroll_y = line_height * total_lines.saturating_sub(1) as f32;
        scroll.y = scroll.y.clamp(px(0.), max_scroll_y);

        let first_line = (scroll.y / line_height).floor() as usize;
        let visible_count = (text_bounds.size.height / line_height).ceil() as usize + 1;
        let last_line = (first_line + visible_count).min(total_lines);

        let selection = state.selection().range();
        let marked = state.marked_range();

        let mut lines = Vec::with_capacity(last_line - first_line);
        let mut line_numbers = Vec::with_capacity(last_line - first_line);
        let mut selections = Vec::new();
        let mut cursor_x = px(0.);

        for line in first_line..last_line {
            let line_start = buffer.line_to_char(line);
            let line_len = buffer.line_len(line);
            // Таб пока показываем как один пробел: та же длина в байтах, индексы не съезжают.
            // Настоящая ширина табуляции появится вместе с display map на этапе 2.
            let text: String = buffer
                .line_text(line)
                .chars()
                .map(|c| if c == '\t' { ' ' } else { c })
                .collect();

            // Раны: подчёркиваем «составляемый» IME-текст.
            let mut runs = Vec::new();
            match &marked {
                Some(m) if m.start < line_start + line_len && m.end > line_start => {
                    let ms = char_to_byte(&text, m.start.saturating_sub(line_start));
                    let me = char_to_byte(&text, (m.end - line_start).min(line_len));
                    runs.push(run(ms, theme.text));
                    runs.push(TextRun {
                        underline: Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(theme.text),
                            wavy: false,
                        }),
                        ..run(me - ms, theme.text)
                    });
                    runs.push(run(text.len() - me, theme.text));
                    runs.retain(|r| r.len > 0);
                }
                _ => runs.push(run(text.len(), theme.text)),
            }
            let shaped = text_system.shape_line(text.clone().into(), font_size, &runs, None);

            let y = text_bounds.top() + line_height * line as f32 - scroll.y;

            // Выделение на этой строке.
            let line_end_with_newline = line_start + line_len + 1;
            if !selection.is_empty()
                && selection.start < line_end_with_newline
                && selection.end > line_start
            {
                let sc = selection.start.saturating_sub(line_start).min(line_len);
                let ec = (selection.end - line_start).min(line_len);
                let x0 = shaped.x_for_index(char_to_byte(&text, sc));
                let mut x1 = shaped.x_for_index(char_to_byte(&text, ec));
                // Если выделение уходит за конец строки, показываем выделенный перевод строки.
                if selection.end > line_start + line_len {
                    x1 += digit_width;
                }
                selections.push(gpui::fill(
                    Bounds::from_corners(
                        point(text_bounds.left() + x0 - scroll.x, y),
                        point(text_bounds.left() + x1 - scroll.x, y + line_height),
                    ),
                    theme.selection,
                ));
            }

            if line == cursor_line {
                cursor_x = shaped.x_for_index(char_to_byte(&text, cursor_col));
            }

            let number_color = if line == cursor_line {
                theme.line_number_active
            } else {
                theme.line_number
            };
            let number = (line + 1).to_string();
            let number_shaped = text_system.shape_line(
                number.clone().into(),
                font_size,
                &[run(number.len(), number_color)],
                None,
            );
            let number_x = bounds.left() + gutter_width - px(GUTTER_PADDING) - number_shaped.width;
            line_numbers.push((number_shaped, number_x));

            lines.push(shaped);
        }

        // Горизонтальная автопрокрутка.
        if editor.autoscroll {
            let margin = digit_width * 4.;
            let width = text_bounds.size.width;
            if cursor_x - scroll.x > width - margin {
                scroll.x = cursor_x - width + margin;
            } else if cursor_x < scroll.x + margin {
                scroll.x = (cursor_x - margin).max(px(0.));
            }
        }

        let cursor_y = text_bounds.top() + line_height * cursor_line as f32 - scroll.y;
        let active_line = (selection.is_empty()).then(|| {
            fill(
                Bounds::from_corners(
                    point(bounds.left(), cursor_y),
                    point(bounds.right(), cursor_y + line_height),
                ),
                theme.active_line,
            )
        });
        let cursor = focused.then(|| {
            fill(
                Bounds::new(
                    point(text_bounds.left() + cursor_x - scroll.x, cursor_y),
                    size(px(2.), line_height),
                ),
                theme.cursor,
            )
        });

        // Сдвиг выделений после горизонтальной автопрокрутки (они считались со старым scroll.x).
        let dx = editor.scroll.x - scroll.x;
        if dx != px(0.) {
            for q in &mut selections {
                q.bounds.origin.x += dx;
            }
        }

        PrepaintState {
            line_height,
            text_bounds,
            scroll,
            first_line,
            lines,
            line_numbers,
            selections,
            active_line,
            cursor,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        // Регистрируем обработчик системного ввода для этого кадра: пока редактор
        // в фокусе, весь набранный текст (и IME) приходит в EditorView.
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );

        let line_height = prepaint.line_height;
        let text_bounds = prepaint.text_bounds;
        let scroll = prepaint.scroll;

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(q) = prepaint.active_line.take() {
                window.paint_quad(q);
            }

            // Номера строк.
            for (i, (number, x)) in prepaint.line_numbers.iter().enumerate() {
                let y =
                    text_bounds.top() + line_height * (prepaint.first_line + i) as f32 - scroll.y;
                let _ = number.paint(
                    point(*x, y),
                    line_height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }

            // Текст и выделение обрезаем по области текста, чтобы при горизонтальной
            // прокрутке он не залезал на номера строк.
            window.with_content_mask(
                Some(ContentMask {
                    bounds: text_bounds,
                }),
                |window| {
                    for q in prepaint.selections.drain(..) {
                        window.paint_quad(q);
                    }
                    for (i, line) in prepaint.lines.iter().enumerate() {
                        let y = text_bounds.top() + line_height * (prepaint.first_line + i) as f32
                            - scroll.y;
                        let origin = point(text_bounds.left() - scroll.x, y);
                        let _ = line.paint(
                            origin,
                            line_height,
                            gpui::TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                    if let Some(cursor) = prepaint.cursor.take() {
                        window.paint_quad(cursor);
                    }
                },
            );
        });

        let snapshot = LayoutSnapshot {
            text_bounds,
            line_height,
            scroll,
            first_line: prepaint.first_line,
            lines: std::mem::take(&mut prepaint.lines),
        };
        self.editor.update(cx, |editor, _| {
            editor.scroll = scroll;
            editor.autoscroll = false;
            editor.layout = Some(snapshot);
        });
    }
}

// ----------------------------------------------------------------------
// Конвертация индексов: GPUI раскладывает строки в байтах UTF-8, ядро — в символах.
// ----------------------------------------------------------------------

fn char_to_byte(text: &str, col: usize) -> usize {
    text.char_indices()
        .nth(col)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

fn byte_to_char(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].chars().count()
}

fn utf16_to_char_in(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.chars().enumerate() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16();
    }
    text.chars().count()
}
