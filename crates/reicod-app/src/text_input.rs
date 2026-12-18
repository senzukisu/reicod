//! Single-line text field on top of `EditorState`, with IME support.
//! Keys come from the editor actions bound in the `TextInput` context.

use std::ops::Range;

use gpui::{
    div, fill, point, prelude::*, px, size, App, Bounds, ClipboardItem, Context, CursorStyle,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    ShapedLine, SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window,
};
use reicod_editor::EditorState;
use reicod_ui::theme;

use crate::editor_view as editor;

pub const KEY_CONTEXT: &str = "TextInput";

pub enum TextInputEvent {
    Changed,
}

impl EventEmitter<TextInputEvent> for TextInput {}

pub struct TextInput {
    focus_handle: FocusHandle,
    state: EditorState,
    placeholder: SharedString,
    /// Russian and English placeholder, looked up again on every frame so it
    /// follows a language change.
    translated: Option<(&'static str, &'static str)>,
    selecting: bool,
    scroll_x: Pixels,
    /// Last frame's layout, for clicks and IME.
    layout: Option<(Bounds<Pixels>, ShapedLine)>,
}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            state: EditorState::from_text(""),
            placeholder: placeholder.into(),
            translated: None,
            selecting: false,
            scroll_x: px(0.),
            layout: None,
        }
    }

    /// A field whose placeholder is `t(ru, en)` in the current language.
    pub fn translated(ru: &'static str, en: &'static str, cx: &mut Context<Self>) -> Self {
        let mut input = Self::new(crate::i18n::t(ru, en), cx);
        input.translated = Some((ru, en));
        input
    }

    fn placeholder(&self) -> SharedString {
        match self.translated {
            Some((ru, en)) => crate::i18n::t(ru, en).into(),
            None => self.placeholder.clone(),
        }
    }

    pub fn text(&self) -> String {
        self.state.text()
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>) {
        self.placeholder = placeholder.into();
        self.translated = None;
    }

    /// Replaces the text and selects all of it.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
        if text != self.text() {
            self.state = EditorState::from_text(&text);
            cx.emit(TextInputEvent::Changed);
        }
        self.state.select_all();
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.text().is_empty() {
            self.state = EditorState::from_text("");
            cx.emit(TextInputEvent::Changed);
            cx.notify();
        }
    }

    fn update(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut EditorState),
    ) {
        let version = self.state.buffer().version();
        f(&mut self.state);
        if version != self.state.buffer().version() {
            window.notify_text_input_changed(&self.focus_handle);
            cx.emit(TextInputEvent::Changed);
        } else {
            window.notify_text_selection_changed(&self.focus_handle);
        }
        cx.notify();
    }

    fn index_for_x(&self, x: Pixels) -> usize {
        let Some((bounds, line)) = &self.layout else {
            return 0;
        };
        let byte = line.closest_index_for_x(x - bounds.left() + self.scroll_x);
        // an empty field shows its placeholder, so the line may not be our text
        chars_before(&self.state.text(), byte)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let index = self.index_for_x(event.position.x);
        self.selecting = true;
        self.update(window, cx, |s| match event.click_count {
            2 => s.select_word_at(index),
            3.. => s.select_all(),
            _ => s.set_cursor(index, event.modifiers.shift),
        });
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selecting && event.dragging() {
            let index = self.index_for_x(event.position.x);
            self.update(window, cx, |s| s.set_cursor(index, true));
        }
    }

    fn copy(&mut self, _: &editor::Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.state.selection().is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.state.selected_text()));
        }
    }

    fn cut(&mut self, _: &editor::Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state.selection().is_empty() {
            let text = self.state.selected_text();
            self.update(window, cx, |s| s.insert(""));
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, _: &editor::Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let line = text.replace(['\r', '\n'], " ");
            self.update(window, cx, |s| s.insert(&line));
        }
    }
}

macro_rules! input_actions {
    ($($method:ident: $action:ty => |$s:ident| $body:expr;)*) => {
        impl TextInput {
            $(
                fn $method(&mut self, _: &$action, window: &mut Window, cx: &mut Context<Self>) {
                    self.update(window, cx, |$s| { $body; });
                }
            )*
        }
    };
}

input_actions! {
    move_left: editor::MoveLeft => |s| s.move_left(false);
    move_right: editor::MoveRight => |s| s.move_right(false);
    select_left: editor::SelectLeft => |s| s.move_left(true);
    select_right: editor::SelectRight => |s| s.move_right(true);
    move_word_left: editor::MoveWordLeft => |s| s.move_word_left(false);
    move_word_right: editor::MoveWordRight => |s| s.move_word_right(false);
    select_word_left: editor::SelectWordLeft => |s| s.move_word_left(true);
    select_word_right: editor::SelectWordRight => |s| s.move_word_right(true);
    move_start: editor::MoveLineStart => |s| s.move_doc_start(false);
    move_end: editor::MoveLineEnd => |s| s.move_doc_end(false);
    select_start: editor::SelectLineStart => |s| s.move_doc_start(true);
    select_end: editor::SelectLineEnd => |s| s.move_doc_end(true);
    select_all: editor::SelectAll => |s| s.select_all();
    backspace: editor::Backspace => |s| s.backspace();
    delete: editor::Delete => |s| s.delete_forward();
    delete_word_left: editor::DeleteWordLeft => |s| s.delete_word_left();
    delete_word_right: editor::DeleteWordRight => |s| s.delete_word_right();
    undo: editor::Undo => |s| s.undo();
    redo: editor::Redo => |s| s.redo();
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("text-input")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex_1()
            .h_full()
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::move_left))
            .on_action(cx.listener(Self::move_right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::move_word_left))
            .on_action(cx.listener(Self::move_word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::move_start))
            .on_action(cx.listener(Self::move_end))
            .on_action(cx.listener(Self::select_start))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(InputElement { input: cx.entity() })
    }
}

struct InputElement {
    input: Entity<TextInput>,
}

struct InputPrepaint {
    line: ShapedLine,
    scroll_x: Pixels,
    selection: Option<gpui::PaintQuad>,
    cursor: Option<gpui::PaintQuad>,
}

impl Element for InputElement {
    type RequestLayoutState = ();
    type PrepaintState = InputPrepaint;

    fn id(&self) -> Option<gpui::ElementId> {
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
        style.size.height = window.line_height().into();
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
    ) -> InputPrepaint {
        let theme = theme(cx).clone();
        let input = self.input.read(cx);
        let text = input.state.text();
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let run = |len: usize, color| TextRun {
            len,
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };

        let to_byte = |chars: usize| {
            text.char_indices()
                .nth(chars)
                .map_or(text.len(), |(b, _)| b)
        };
        let (display, runs): (SharedString, Vec<TextRun>) = if text.is_empty() {
            let placeholder = input.placeholder();
            let len = placeholder.len();
            (placeholder, vec![run(len, theme.text_muted)])
        } else {
            let runs = match input.state.marked_range() {
                Some(m) => {
                    let (start, end) = (to_byte(m.start), to_byte(m.end));
                    vec![
                        run(start, theme.text),
                        TextRun {
                            underline: Some(UnderlineStyle {
                                thickness: px(1.),
                                color: Some(theme.text),
                                wavy: false,
                            }),
                            ..run(end - start, theme.text)
                        },
                        run(text.len() - end, theme.text),
                    ]
                    .into_iter()
                    .filter(|r| r.len > 0)
                    .collect()
                }
                None => vec![run(text.len(), theme.text)],
            };
            (text.clone().into(), runs)
        };
        let line = window
            .text_system()
            .shape_line(display, font_size, &runs, None);

        let selection = input.state.selection();
        let cursor_x = if text.is_empty() {
            px(0.)
        } else {
            line.x_for_index(to_byte(selection.head))
        };
        let mut scroll_x = input.scroll_x;
        if cursor_x - scroll_x > bounds.size.width - px(2.) {
            scroll_x = cursor_x - bounds.size.width + px(2.);
        } else if cursor_x < scroll_x {
            scroll_x = cursor_x;
        }

        let range = selection.range();
        let selection = (!range.is_empty() && !text.is_empty()).then(|| {
            let x0 = line.x_for_index(to_byte(range.start));
            let x1 = line.x_for_index(to_byte(range.end));
            fill(
                Bounds::from_corners(
                    point(bounds.left() + x0 - scroll_x, bounds.top()),
                    point(bounds.left() + x1 - scroll_x, bounds.bottom()),
                ),
                theme.selection,
            )
        });
        let cursor = input.focus_handle.is_focused(window).then(|| {
            fill(
                Bounds::new(
                    point(bounds.left() + cursor_x - scroll_x, bounds.top()),
                    size(px(1.5), bounds.size.height),
                ),
                theme.cursor,
            )
        });
        InputPrepaint {
            line,
            scroll_x,
            selection,
            cursor,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut InputPrepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );

        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if let Some(q) = prepaint.selection.take() {
                window.paint_quad(q);
            }
            let origin = point(bounds.left() - prepaint.scroll_x, bounds.top());
            let _ = prepaint.line.paint(
                origin,
                bounds.size.height,
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            );
            if let Some(q) = prepaint.cursor.take() {
                window.paint_quad(q);
            }
        });

        let line = prepaint.line.clone();
        let scroll_x = prepaint.scroll_x;
        self.input.update(cx, |input, _| {
            input.scroll_x = scroll_x;
            input.layout = Some((bounds, line));
        });
    }
}

impl EntityInputHandler for TextInput {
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
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.state.selection();
        Some(UTF16Selection {
            range: self.state.buffer().range_to_utf16(&selection.range()),
            reversed: selection.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.state
            .marked_range()
            .map(|r| self.state.buffer().range_to_utf16(&r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update(window, cx, |s| s.unmark_text());
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // enter and pasted newlines don't belong in a single-line field
        let text = text.replace(['\r', '\n'], "");
        let range = range_utf16.map(|r| self.state.buffer().range_from_utf16(&r));
        self.update(window, cx, |s| s.replace_text_in_range(range, &text));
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
        let selected = new_selected_range_utf16.map(|r| {
            editor::utf16_to_char_in(new_text, r.start)..editor::utf16_to_char_in(new_text, r.end)
        });
        self.update(window, cx, |s| {
            s.replace_and_mark_text_in_range(range, new_text, selected)
        });
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (bounds, line) = self.layout.as_ref()?;
        let text = self.state.text();
        let start = self.state.buffer().utf16_to_char(range_utf16.start);
        let byte = text
            .char_indices()
            .nth(start)
            .map_or(text.len(), |(b, _)| b);
        let x = line.x_for_index(byte.min(line.text.len()));
        Some(Bounds::new(
            point(bounds.left() + x - self.scroll_x, bounds.top()),
            size(px(1.), bounds.size.height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let index = self.index_for_x(point.x);
        Some(self.state.buffer().char_to_utf16(index))
    }
}

/// How many chars of `text` come before byte `byte`, for any `byte`: past the
/// end, or inside a multi-byte char.
fn chars_before(text: &str, byte: usize) -> usize {
    let mut byte = byte.min(text.len());
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    text[..byte].chars().count()
}

#[cfg(test)]
mod tests {
    use super::chars_before;

    #[test]
    fn any_byte_is_safe() {
        // a click on the placeholder of an empty field
        assert_eq!(chars_before("", 14), 0);
        assert_eq!(chars_before("abc", 2), 2);
        assert_eq!(chars_before("abc", 99), 3);
        // "п" is two bytes; byte 1 is inside it
        assert_eq!(chars_before("привет", 1), 0);
        assert_eq!(chars_before("привет", 4), 2);
    }
}
