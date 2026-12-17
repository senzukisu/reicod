//! One terminal: keys go to the shell, `TerminalElement` draws its screen.

use std::path::PathBuf;

use gpui::{
    fill, font, point, prelude::*, px, size, App, Bounds, ContentMask, Context, Element, ElementId,
    Entity, EventEmitter, FocusHandle, Focusable, FontStyle, FontWeight, GlobalElementId, Hsla,
    KeyDownEvent, LayoutId, PaintQuad, Pixels, Rgba, ScrollEvent, ShapedLine, SharedString, Style,
    Task, TextRun, UnderlineStyle, Window,
};
use reicod_terminal::{
    keys, CursorShape, Key, Modifiers, Palette, Rgb, Snapshot, Terminal, TerminalEvent,
    TerminalOptions,
};
use reicod_ui::theme;

pub const KEY_CONTEXT: &str = "Terminal";

pub enum TerminalViewEvent {
    TitleChanged,
    Exited,
}

impl EventEmitter<TerminalViewEvent> for TerminalView {}

pub struct TerminalView {
    focus_handle: FocusHandle,
    terminal: Option<Terminal>,
    title: SharedString,
    error: Option<String>,
    /// Wheel movement not yet turned into whole lines.
    scroll_remainder: Pixels,
    line_height: Pixels,
    _events: Task<()>,
}

impl TerminalView {
    pub fn new(working_directory: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let (tx, rx) = async_channel::unbounded();
        let settings = crate::settings::get(cx).terminal.clone();
        let working_directory = match settings.working_directory {
            reicod_settings::WorkingDirectory::Project => working_directory,
            reicod_settings::WorkingDirectory::Home => home_dir().or(working_directory),
        };
        let options = TerminalOptions {
            shell: settings.shell.map(|shell| (shell, settings.args)),
            working_directory,
            columns: 80,
            lines: 24,
            scrollback: settings.scrollback,
            cursor: match settings.cursor_shape {
                reicod_settings::TerminalCursor::Block => CursorShape::Block,
                reicod_settings::TerminalCursor::Bar => CursorShape::Beam,
                reicod_settings::TerminalCursor::Underline => CursorShape::Underline,
            },
        };
        let (terminal, error) = match Terminal::spawn(options, move |event| {
            let _ = tx.try_send(event);
        }) {
            Ok(terminal) => (Some(terminal), None),
            Err(err) => (
                None,
                Some(crate::tr!(
                    "Не удалось запустить оболочку: {err}",
                    "Couldn't start the shell: {err}",
                    "Не вдалося запустити оболонку: {err}"
                )),
            ),
        };

        let events = cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                // a burst of output is one redraw
                let mut events = vec![event];
                while let Ok(event) = rx.try_recv() {
                    events.push(event);
                }
                let alive = this.update(cx, |this, cx| {
                    for event in events {
                        match event {
                            TerminalEvent::Changed | TerminalEvent::Bell => {}
                            TerminalEvent::Title(title) => {
                                this.title = title.into();
                                cx.emit(TerminalViewEvent::TitleChanged);
                            }
                            TerminalEvent::Exited => cx.emit(TerminalViewEvent::Exited),
                        }
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        });

        Self {
            focus_handle: cx.focus_handle(),
            terminal,
            title: SharedString::default(),
            error,
            scroll_remainder: px(0.),
            line_height: px(18.),
            _events: events,
        }
    }

    /// The title the shell set, if any.
    pub fn title(&self) -> Option<SharedString> {
        (!self.title.is_empty()).then(|| self.title.clone())
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = &self.terminal else {
            return;
        };
        let keystroke = &event.keystroke;
        let m = keystroke.modifiers;
        // Ctrl+V and Ctrl+Shift+V paste, like Windows Terminal
        if m.control && !m.alt && keystroke.key == "v" {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                terminal.paste(&text);
            }
            cx.stop_propagation();
            return;
        }
        let key = Key {
            name: &keystroke.key,
            text: keystroke.key_char.as_deref(),
            modifiers: Modifiers {
                ctrl: m.control,
                alt: m.alt,
                shift: m.shift,
            },
        };
        if let Some(bytes) = keys::encode(key, terminal.app_cursor()) {
            terminal.write(bytes);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = &self.terminal else {
            return;
        };
        self.scroll_remainder += event.delta.pixel_delta(self.line_height).y;
        let lines = (self.scroll_remainder / self.line_height) as i32;
        if lines == 0 {
            return;
        }
        self.scroll_remainder -= self.line_height * lines as f32;
        if terminal.alt_screen() {
            // full-screen programs (less, vim) get arrow keys instead
            let arrow: &[u8] = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
            terminal.write(arrow.repeat(lines.unsigned_abs() as usize));
        } else {
            terminal.scroll(lines);
        }
        cx.notify();
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TerminalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let base = gpui::div()
            .id("terminal")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .px_2()
            .pt_1()
            .bg(theme.editor_background)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_click(cx.listener(|this, _, window, cx| this.focus_handle.focus(window, cx)));
        match &self.error {
            Some(error) => base.text_color(theme.error).child(error.clone()),
            None => base.child(TerminalElement { view: cx.entity() }),
        }
    }
}

fn palette(cx: &App) -> Palette {
    let theme = theme(cx);
    let to_rgb = |c: Hsla| {
        let c = Rgba::from(c);
        Rgb {
            r: (c.r * 255.).round() as u8,
            g: (c.g * 255.).round() as u8,
            b: (c.b * 255.).round() as u8,
        }
    };
    let mut palette = if theme.is_dark {
        Palette::dark()
    } else {
        Palette::light()
    };
    palette.background = to_rgb(theme.editor_background);
    palette.foreground = to_rgb(theme.text);
    palette.cursor = to_rgb(theme.cursor);
    palette
}

fn hsla(c: Rgb) -> Hsla {
    Rgba {
        r: c.r as f32 / 255.,
        g: c.g as f32 / 255.,
        b: c.b as f32 / 255.,
        a: 1.,
    }
    .into()
}

struct TerminalElement {
    view: Entity<TerminalView>,
}

struct PrepaintState {
    lines: Vec<ShapedLine>,
    backgrounds: Vec<PaintQuad>,
    cursor: Option<PaintQuad>,
    line_height: Pixels,
}

impl Element for TerminalElement {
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
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.).into();
        style.size.height = gpui::relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> PrepaintState {
        let theme = theme(cx).clone();
        let settings = crate::settings::get(cx).terminal.clone();
        let font_size = px(settings.font_size.unwrap_or(theme.buffer_font_size));
        let line_height = (font_size * settings.line_height).round();
        let family = settings
            .font_family
            .map(SharedString::from)
            .unwrap_or(theme.buffer_font_family.clone());
        let text_system = window.text_system().clone();

        let base_run = |len: usize, color: Hsla| TextRun {
            len,
            font: font(family.clone()),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let cell_width = text_system
            .shape_line("M".into(), font_size, &[base_run(1, theme.text)], None)
            .width;
        let columns = (bounds.size.width / cell_width).floor().max(2.) as u16;
        let rows = (bounds.size.height / line_height).floor().max(1.) as u16;

        let view = self.view.read(cx);
        let focused = view.focus_handle.is_focused(window);
        let Some(terminal) = &view.terminal else {
            return PrepaintState {
                lines: Vec::new(),
                backgrounds: Vec::new(),
                cursor: None,
                line_height,
            };
        };
        terminal.resize(
            columns,
            rows,
            f32::from(cell_width) as u16,
            f32::from(line_height) as u16,
        );
        let snapshot: Snapshot = terminal.snapshot(&palette(cx));
        let default_bg = snapshot.background;

        let mut lines = Vec::with_capacity(snapshot.rows.len());
        let mut backgrounds = Vec::new();
        for (row_ix, row) in snapshot.rows.iter().enumerate() {
            let y = bounds.top() + line_height * row_ix as f32;
            let mut text = String::new();
            let mut runs: Vec<TextRun> = Vec::new();
            let mut skip_spacer = false;
            for (col, cell) in row.iter().enumerate() {
                if cell.bg != default_bg {
                    let width = if cell.wide { 2. } else { 1. };
                    backgrounds.push(fill(
                        Bounds::new(
                            point(bounds.left() + cell_width * col as f32, y),
                            size(cell_width * width, line_height),
                        ),
                        hsla(cell.bg),
                    ));
                }
                // the cell after a wide char is a spacer; the glyph already covers it
                if std::mem::take(&mut skip_spacer) {
                    continue;
                }
                skip_spacer = cell.wide;
                let len = cell.c.len_utf8();
                text.push(cell.c);
                let mut run = base_run(len, hsla(cell.fg));
                if cell.bold {
                    run.font.weight = FontWeight::BOLD;
                }
                if cell.italic {
                    run.font.style = FontStyle::Italic;
                }
                if cell.underline {
                    run.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(hsla(cell.fg)),
                        wavy: false,
                    });
                }
                match runs.last_mut() {
                    Some(last)
                        if last.color == run.color
                            && last.font == run.font
                            && last.underline == run.underline =>
                    {
                        last.len += len
                    }
                    _ => runs.push(run),
                }
            }
            lines.push(text_system.shape_line(text.into(), font_size, &runs, None));
        }

        let cursor = snapshot.cursor.map(|(line, col, shape)| {
            let origin = point(
                bounds.left() + cell_width * col as f32,
                bounds.top() + line_height * line as f32,
            );
            let color = hsla(snapshot.cursor_color);
            match (shape, focused) {
                (CursorShape::Beam, _) => {
                    fill(Bounds::new(origin, size(px(2.), line_height)), color)
                }
                (CursorShape::Underline, _) => fill(
                    Bounds::new(
                        point(origin.x, origin.y + line_height - px(2.)),
                        size(cell_width, px(2.)),
                    ),
                    color,
                ),
                (CursorShape::Block, true) => fill(
                    Bounds::new(origin, size(cell_width, line_height)),
                    Hsla { a: 0.6, ..color },
                ),
                (CursorShape::Block, false) => gpui::outline(
                    Bounds::new(origin, size(cell_width, line_height)),
                    color,
                    gpui::BorderStyle::Solid,
                ),
            }
        });

        PrepaintState {
            lines,
            backgrounds,
            cursor,
            line_height,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let line_height = prepaint.line_height;
        self.view
            .update(cx, |view, _| view.line_height = line_height);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for q in prepaint.backgrounds.drain(..) {
                window.paint_quad(q);
            }
            for (i, line) in prepaint.lines.iter().enumerate() {
                let origin = point(bounds.left(), bounds.top() + line_height * i as f32);
                let _ = line.paint(origin, line_height, gpui::TextAlign::Left, None, window, cx);
            }
            if let Some(cursor) = prepaint.cursor.take() {
                window.paint_quad(cursor);
            }
        });
    }
}

fn home_dir() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}
