//! The rendered note next to its source. It follows the editor as you type,
//! marks the block the cursor is in, and a click on a block puts the cursor there.

use std::ops::Range;

use gpui::{
    div, font, prelude::*, px, App, Context, ElementId, Entity, FontStyle, FontWeight,
    HighlightStyle, InteractiveText, IntoElement, SharedString, StrikethroughStyle, StyledText,
    Subscription, UnderlineStyle, WeakEntity, Window,
};
use reicod_notes::markdown::{self, Block, Inline, Marker, Target};
use reicod_ui::theme;

use crate::editor_view::EditorView;
use crate::i18n::t;
use crate::workspace::Workspace;

/// Notes bigger than this aren't previewed: re-rendering them on each key would lag.
const MAX_BYTES: usize = 512 * 1024;

pub struct MarkdownPreview {
    workspace: WeakEntity<Workspace>,
    editor: Option<Entity<EditorView>>,
    _observe: Option<Subscription>,
    /// Parsed blocks and the buffer version they're for.
    blocks: Vec<Block>,
    version: Option<u64>,
    /// Buffer version and cursor line on screen.
    shown: Option<(u64, usize)>,
}

impl MarkdownPreview {
    pub fn new(workspace: WeakEntity<Workspace>) -> Self {
        Self {
            workspace,
            editor: None,
            _observe: None,
            blocks: Vec::new(),
            version: None,
            shown: None,
        }
    }

    /// Shows fixed text, with no editor behind it (release notes).
    pub fn with_text(text: &str) -> Self {
        Self {
            workspace: WeakEntity::new_invalid(),
            editor: None,
            _observe: None,
            blocks: markdown::blocks(text),
            version: None,
            shown: None,
        }
    }

    /// Follows `editor` from now on. Cheap when it's the same one.
    pub fn set_editor(&mut self, editor: &Entity<EditorView>, cx: &mut Context<Self>) {
        if self.editor.as_ref() == Some(editor) {
            return;
        }
        // the editor redraws for its blinking cursor too, the note needn't
        self._observe = Some(cx.observe(editor, |this, editor, cx| {
            if this.shown != Some(place(editor.read(cx))) {
                cx.notify();
            }
        }));
        self.editor = Some(editor.clone());
        self.version = None;
        cx.notify();
    }

    fn refresh(&mut self, cx: &App) -> Option<usize> {
        let editor = self.editor.as_ref()?.read(cx);
        let buffer = editor.state().buffer();
        let (_, cursor_line) = place(editor);
        self.shown = Some((buffer.version(), cursor_line));
        if self.version != Some(buffer.version()) {
            self.version = Some(buffer.version());
            self.blocks = if buffer.rope().len_bytes() <= MAX_BYTES {
                markdown::blocks(&buffer.text())
            } else {
                Vec::new()
            };
        }
        Some(cursor_line)
    }
}

/// What the preview depends on: the text and the line the cursor is on.
fn place(editor: &EditorView) -> (u64, usize) {
    let buffer = editor.state().buffer();
    (
        buffer.version(),
        buffer.char_to_line(editor.state().cursor()),
    )
}

impl Render for MarkdownPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cursor_line = self.refresh(cx);
        let theme = theme(cx).clone();
        let current = self
            .blocks
            .iter()
            .rposition(|b| cursor_line.is_some_and(|line| b.line() <= line))
            .unwrap_or(usize::MAX);

        let mut body = div().flex().flex_col().gap_2().px_6().py_5();
        if self.blocks.is_empty() {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child(t("Пустая заметка", "Empty note")),
            );
        }
        for (ix, block) in self.blocks.iter().enumerate() {
            let line = block.line();
            let content = self.block(ix, block, cx);
            let editor = self.editor.clone();
            body = body.child(
                div()
                    .id(ElementId::NamedInteger("md-block".into(), ix as u64))
                    .pl_3()
                    .border_l_2()
                    .border_color(if ix == current {
                        theme.text_accent.opacity(0.6)
                    } else {
                        gpui::transparent_black()
                    })
                    .child(content)
                    .on_click(move |_, window, cx| {
                        if let Some(editor) = &editor {
                            editor.update(cx, |editor, cx| editor.go_to_line(line, window, cx));
                        }
                    }),
            );
        }

        div()
            .id("markdown-preview")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.editor_background)
            .text_color(theme.text)
            .child(body)
    }
}

impl MarkdownPreview {
    fn block(&self, ix: usize, block: &Block, cx: &App) -> gpui::AnyElement {
        let theme = theme(cx);
        match block {
            Block::Heading { level, inline, .. } => {
                let size = match level {
                    1 => px(26.),
                    2 => px(21.),
                    3 => px(18.),
                    _ => px(15.),
                };
                div()
                    .when(*level <= 2, |el| el.pt_2())
                    .text_size(size)
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(*level <= 2, |el| {
                        el.pb_1().border_b_1().border_color(theme.border)
                    })
                    .child(self.inline(ix, 0, inline, cx))
                    .into_any_element()
            }
            Block::Paragraph { inline, .. } => div()
                .text_sm()
                .line_height(px(22.))
                .child(self.inline(ix, 0, inline, cx))
                .into_any_element(),
            Block::Item {
                depth,
                marker,
                inline,
                ..
            } => {
                let bullet: SharedString = match marker {
                    Marker::Bullet => "•".into(),
                    Marker::Number(n) => format!("{n}.").into(),
                    Marker::Task(true) => "☑".into(),
                    Marker::Task(false) => "☐".into(),
                };
                let done = matches!(marker, Marker::Task(true));
                div()
                    .pl(px(18. * *depth as f32))
                    .flex()
                    .gap_2()
                    .text_sm()
                    .child(
                        div()
                            .w(px(18.))
                            .flex_none()
                            .text_color(if matches!(marker, Marker::Task(_)) {
                                theme.text_accent
                            } else {
                                theme.text_muted
                            })
                            .child(bullet),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(done, |el| el.text_color(theme.text_muted))
                            .child(self.inline(ix, 0, inline, cx)),
                    )
                    .into_any_element()
            }
            Block::Quote { inline, .. } => div()
                .pl_3()
                .border_l_2()
                .border_color(theme.border)
                .text_sm()
                .text_color(theme.text_muted)
                .child(self.inline(ix, 0, inline, cx))
                .into_any_element(),
            Block::Code { lang, text, .. } => div()
                .p_3()
                .rounded_md()
                .bg(theme.panel_background)
                .border_1()
                .border_color(theme.border)
                .font(font(theme.buffer_font_family.clone()))
                .text_xs()
                .flex()
                .flex_col()
                .gap_1()
                .when(!lang.is_empty(), |el| {
                    el.child(div().text_color(theme.text_muted).child(lang.clone()))
                })
                .child(text.clone())
                .into_any_element(),
            Block::Table { header, rows, .. } => {
                let row = |cells: &[Inline], r: usize, head: bool| {
                    let mut el = div()
                        .flex()
                        .when(!head, |el| el.border_t_1().border_color(theme.border));
                    for (c, cell) in cells.iter().enumerate() {
                        el = el.child(
                            div()
                                .flex_1()
                                .px_2()
                                .py_1()
                                .when(head, |el| el.font_weight(FontWeight::SEMIBOLD))
                                .child(self.inline(ix, 1 + r * 64 + c, cell, cx)),
                        );
                    }
                    el
                };
                let mut table = div()
                    .text_sm()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .child(row(header, 0, true));
                for (r, cells) in rows.iter().enumerate() {
                    table = table.child(row(cells, r + 1, false));
                }
                table.into_any_element()
            }
            Block::Rule { .. } => div().my_2().h(px(1.)).bg(theme.border).into_any_element(),
        }
    }

    /// One styled line; links are clickable. `sub` keeps ids unique in tables.
    fn inline(&self, ix: usize, sub: usize, inline: &Inline, cx: &App) -> gpui::AnyElement {
        let theme = theme(cx);
        let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        for (range, style) in &inline.styles {
            highlights.push((
                range.clone(),
                HighlightStyle {
                    font_weight: style.bold.then_some(FontWeight::BOLD),
                    font_style: style.italic.then_some(FontStyle::Italic),
                    background_color: style.code.then_some(theme.element_selected),
                    strikethrough: style.strike.then(|| StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    }),
                    ..Default::default()
                },
            ));
        }
        for (range, target) in &inline.links {
            let missing = matches!(target, Target::Note(name) if !self.note_exists(name, cx));
            highlights.push((
                range.clone(),
                HighlightStyle {
                    color: Some(if missing {
                        theme.text_muted
                    } else {
                        theme.text_accent
                    }),
                    underline: (!matches!(target, Target::Tag(_))).then(|| UnderlineStyle {
                        thickness: px(1.),
                        color: None,
                        wavy: false,
                    }),
                    ..Default::default()
                },
            ));
        }
        // highlights must be sorted and not overlap
        highlights.sort_by_key(|(r, _)| r.start);
        let mut merged: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        for (range, style) in highlights {
            match merged.last_mut() {
                Some((last, last_style)) if range.start < last.end => {
                    // a link over styled text: keep both, split the overlap
                    let overlap = range.start..last.end.min(range.end);
                    let tail = overlap.end..range.end;
                    let head = last.start..overlap.start;
                    let rest = overlap.end..last.end;
                    let base = *last_style;
                    let both = base.highlight(style);
                    merged.pop();
                    for (r, s) in [(head, base), (overlap, both), (rest, base), (tail, style)] {
                        if !r.is_empty() {
                            merged.push((r, s));
                        }
                    }
                    merged.sort_by_key(|(r, _)| r.start);
                }
                _ => merged.push((range, style)),
            }
        }

        let text = StyledText::new(inline.text.clone()).with_highlights(merged);
        if inline.links.is_empty() {
            return text.into_any_element();
        }
        let ranges = inline.links.iter().map(|(r, _)| r.clone()).collect();
        let targets: Vec<Target> = inline.links.iter().map(|(_, t)| t.clone()).collect();
        let workspace = self.workspace.clone();
        InteractiveText::new(
            ElementId::NamedInteger(format!("md-text-{ix}").into(), sub as u64),
            text,
        )
        .on_click(ranges, move |link, window, cx| match &targets[link] {
            Target::Url(url) => cx.open_url(url),
            Target::Note(name) => {
                let name = name.clone();
                let _ = workspace.update(cx, |ws, cx| ws.follow_link(&name, window, cx));
            }
            Target::Tag(tag) => {
                let tag = tag.to_lowercase();
                let _ = workspace.update(cx, |ws, cx| ws.show_notes_with_tag(&tag, window, cx));
            }
        })
        .into_any_element()
    }

    fn note_exists(&self, name: &str, cx: &App) -> bool {
        let Some(editor) = &self.editor else {
            return true;
        };
        let Some(from) = editor.read(cx).path() else {
            return true;
        };
        let Some(workspace) = self.workspace.upgrade() else {
            return true;
        };
        workspace.read(cx).resolve_note(name, &from)
    }
}
