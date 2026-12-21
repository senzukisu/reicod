//! Lays out and paints what's on screen: visible lines, gutter, selections,
//! scrollbars and the minimap.

use super::*;

pub(super) struct EditorElement {
    pub(super) editor: Entity<EditorView>,
}

pub(super) struct PrepaintState {
    line_height: Pixels,
    text_bounds: Bounds<Pixels>,
    scroll: Point<Pixels>,
    first_line: usize,
    lines: Vec<ShapedLine>,
    line_numbers: Vec<(ShapedLine, Pixels)>,
    selections: Vec<PaintQuad>,
    search_matches: Vec<PaintQuad>,
    active_line: Option<PaintQuad>,
    gutter_marks: Vec<PaintQuad>,
    /// The stopped line's background, then breakpoint dots.
    debug_line: Option<PaintQuad>,
    breakpoints: Vec<PaintQuad>,
    blame: Option<(ShapedLine, Point<Pixels>)>,
    cursor: Option<PaintQuad>,
    rails: Rails,
    /// Still gliding toward this after this frame.
    scroll_target: Option<Pixels>,
    /// Minimap lines and its viewport.
    minimap: Option<(ShapedLines, Point<Pixels>)>,
    minimap_view: Option<PaintQuad>,
    /// Marks along the vertical bar, then the thumbs.
    scrollbars: Vec<PaintQuad>,
    /// Arrow cursor over the scrollbars and the minimap.
    hitboxes: Vec<Hitbox>,
}

const GUTTER_PADDING: f32 = 16.;
pub(super) const TEXT_PADDING_LEFT: f32 = 8.;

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
        let options = crate::settings::get(cx).editor.clone();
        let editor = self.editor.read(cx);
        let is_note = editor.is_note();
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

        let digits = buffer.len_lines().to_string().len().max(3);
        let digit_width = text_system
            .shape_line("0".into(), font_size, &[run(1, theme.line_number)], None)
            .width;
        let gutter_width = if options.line_numbers {
            digit_width * digits as f32 + px(GUTTER_PADDING * 2.)
        } else {
            px(GUTTER_PADDING)
        };
        let show_minimap = options.minimap && bounds.size.width > px(MINIMAP_MIN_EDITOR);
        let minimap_width = if show_minimap {
            px(MINIMAP_WIDTH)
        } else {
            px(0.)
        };
        let text_bounds = Bounds::from_corners(
            point(
                bounds.left() + gutter_width + px(TEXT_PADDING_LEFT),
                bounds.top(),
            ),
            point(bounds.right() - minimap_width, bounds.bottom()),
        );

        let (cursor_line, cursor_col) = state.cursor_point();
        let mut scroll = editor.scroll;
        let total_lines = buffer.len_lines();

        // a glide in progress: close part of the gap, by how long the frame took
        let mut scroll_target = editor.scroll_target.filter(|_| !editor.autoscroll);
        if let Some(target) = scroll_target {
            let dt = editor.last_frame.elapsed().as_secs_f32().min(0.1);
            let keep = 0.5f32.powf(dt / SMOOTH_SCROLL_HALF_LIFE);
            scroll.y = target + (scroll.y - target) * keep;
            if (scroll.y - target).abs() < px(0.5) {
                scroll.y = target;
                scroll_target = None;
            }
        }

        if editor.autoscroll {
            let cursor_top = line_height * cursor_line as f32;
            let visible = text_bounds.size.height;
            if cursor_top < scroll.y {
                scroll.y = cursor_top;
            } else if cursor_top + line_height > scroll.y + visible {
                scroll.y = cursor_top + line_height - visible;
            }
        }
        let max_scroll_y = if options.scroll_beyond_last_line {
            line_height * total_lines.saturating_sub(1) as f32
        } else {
            (line_height * total_lines as f32 - text_bounds.size.height).max(px(0.))
        };
        scroll.y = scroll.y.clamp(px(0.), max_scroll_y);

        let first_line = (scroll.y / line_height).floor() as usize;
        let visible_count = (text_bounds.size.height / line_height).ceil() as usize + 1;
        let last_line = (first_line + visible_count).min(total_lines);

        let selection = state.selection().range();
        let marked = state.marked_range();

        let rope = buffer.rope();
        let visible_bytes = rope.line_to_byte(first_line)..rope.line_to_byte(last_line);
        let highlights = editor
            .syntax
            .as_ref()
            .map(|s| s.highlights(rope, visible_bytes))
            .unwrap_or_default();
        let mut next_highlight = 0;

        let mut lines = Vec::with_capacity(last_line - first_line);
        let mut line_numbers = Vec::with_capacity(last_line - first_line);
        let mut selections = Vec::new();
        let mut search_matches = Vec::new();
        let matches = &editor.search.matches;
        let mut next_match = matches.partition_point(|m| m.end <= buffer.line_to_char(first_line));
        let mut cursor_x = px(0.);

        for line in first_line..last_line {
            let line_start = buffer.line_to_char(line);
            let line_len = buffer.line_len(line);
            // TODO: real tab width. A single space keeps byte offsets intact for now.
            let text: String = buffer
                .line_text(line)
                .chars()
                .map(|c| if c == '\t' { ' ' } else { c })
                .collect();

            // highlights are sorted; a multi-line one (block comment) stays for the next lines
            let line_byte = rope.line_to_byte(line);
            let line_end = line_byte + text.len();
            while highlights
                .get(next_highlight)
                .is_some_and(|h| h.range.end <= line_byte)
            {
                next_highlight += 1;
            }
            let colors: Vec<_> = highlights[next_highlight..]
                .iter()
                .take_while(|h| h.range.start < line_end)
                .filter(|h| h.range.end > line_byte)
                .filter_map(|h| {
                    let color = theme.syntax_color(h.id.name())?;
                    Some((
                        h.range.start.max(line_byte) - line_byte
                            ..h.range.end.min(line_end) - line_byte,
                        color,
                    ))
                })
                .collect();
            let mut underlines: Vec<Range<usize>> = marked
                .as_ref()
                .filter(|m| m.start < line_start + line_len && m.end > line_start)
                .map(|m| {
                    char_to_byte(&text, m.start.saturating_sub(line_start))
                        ..char_to_byte(&text, (m.end - line_start).min(line_len))
                })
                .into_iter()
                .collect();
            // [[links]] in notes: accent and underline, over the syntax colors
            let mut links = Vec::new();
            if is_note && text.contains("[[") {
                for link in reicod_notes::parse(&text).links {
                    links.push((link.range.clone(), theme.text_accent));
                    underlines.push(link.range);
                }
            }
            let runs = text_runs(text.len(), &colors, &links, &underlines, theme.text, &run);
            let shaped = text_system.shape_line(text.clone().into(), font_size, &runs, None);

            let y = text_bounds.top() + line_height * line as f32 - scroll.y;

            let line_end_with_newline = line_start + line_len + 1;
            if !selection.is_empty()
                && selection.start < line_end_with_newline
                && selection.end > line_start
            {
                let sc = selection.start.saturating_sub(line_start).min(line_len);
                let ec = (selection.end - line_start).min(line_len);
                let x0 = shaped.x_for_index(char_to_byte(&text, sc));
                let mut x1 = shaped.x_for_index(char_to_byte(&text, ec));
                // show the selected newline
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

            // find results on this line (a regex match can span lines)
            while let Some(m) = matches.get(next_match) {
                if m.start >= line_end_with_newline {
                    break;
                }
                let sc = m.start.saturating_sub(line_start).min(line_len);
                let ec = (m.end.max(line_start) - line_start).min(line_len);
                let x0 = shaped.x_for_index(char_to_byte(&text, sc));
                let x1 = shaped.x_for_index(char_to_byte(&text, ec)).max(x0 + px(2.));
                search_matches.push(gpui::fill(
                    Bounds::from_corners(
                        point(text_bounds.left() + x0 - scroll.x, y),
                        point(text_bounds.left() + x1 - scroll.x, y + line_height),
                    ),
                    theme.search_match,
                ));
                if m.end > line_start + line_len + 1 {
                    break; // continues on the next line
                }
                next_match += 1;
            }

            if line == cursor_line {
                cursor_x = shaped.x_for_index(char_to_byte(&text, cursor_col));
            }

            if options.line_numbers {
                let number_color = if line == cursor_line {
                    theme.line_number_active
                } else {
                    theme.line_number
                };
                let number = if options.relative_line_numbers && line != cursor_line {
                    line.abs_diff(cursor_line)
                } else {
                    line + 1
                }
                .to_string();
                let number_shaped = text_system.shape_line(
                    number.clone().into(),
                    font_size,
                    &[run(number.len(), number_color)],
                    None,
                );
                let number_x =
                    bounds.left() + gutter_width - px(GUTTER_PADDING) - number_shaped.width;
                line_numbers.push((number_shaped, number_x));
            }

            lines.push(shaped);
        }

        // inline blame, a few spaces after the end of the cursor line
        let blame = editor.blame_text().and_then(|text| {
            let line = buffer.char_to_line(state.cursor());
            let shaped = lines.get(line.checked_sub(first_line)?)?;
            let x = text_bounds.left() + shaped.width + digit_width * 4.;
            let y = text_bounds.top() + line_height * line as f32;
            let color = Hsla {
                a: 0.6,
                ..theme.text_muted
            };
            let shaped = text_system.shape_line(
                text.clone().into(),
                font_size,
                &[run(text.len(), color)],
                None,
            );
            Some((shaped, point(x, y)))
        });

        if editor.autoscroll {
            let margin = digit_width * 4.;
            let width = text_bounds.size.width;
            if cursor_x - scroll.x > width - margin {
                scroll.x = cursor_x - width + margin;
            } else if cursor_x < scroll.x + margin {
                scroll.x = (cursor_x - margin).max(px(0.));
            }
        }

        let content_width = digit_width * (editor.widest.1 + 4) as f32;
        let max_scroll_x = (content_width - text_bounds.size.width)
            .max(px(0.))
            .max(scroll.x);
        let max_scroll = point(max_scroll_x, max_scroll_y);
        let dragging = editor.drag.is_some();
        let (mut rails, mut scrollbars) =
            scrollbars(text_bounds, scroll, max_scroll, dragging, &theme);
        // where the changes and find results are, along the vertical bar
        if let Some(rail) = rails.vertical {
            let track = rail.track;
            let lines = total_lines.max(1) as f32;
            let at = |line: usize| track.top() + track.size.height * (line as f32 / lines);
            let mut marks = Vec::new();
            for hunk in &editor.hunks {
                let color = match hunk.change {
                    Change::Added => theme.git_added,
                    Change::Modified => theme.git_modified,
                    Change::Deleted => theme.git_deleted,
                };
                let top = at(hunk.lines.start);
                let height = (at(hunk.lines.end) - top).max(px(2.));
                marks.push(fill(
                    Bounds::new(point(track.left(), top), size(px(3.), height)),
                    color,
                ));
            }
            for m in matches.iter().take(5_000) {
                let top = at(buffer.char_to_line(m.start));
                marks.push(fill(
                    Bounds::new(point(track.right() - px(3.), top), size(px(3.), px(2.))),
                    theme.search_match,
                ));
            }
            scrollbars.splice(0..0, marks);
        }

        let mut minimap_view = None;
        let minimap = if show_minimap {
            let area = Bounds::from_corners(
                point(text_bounds.right(), bounds.top()),
                bounds.bottom_right(),
            );
            let (rail, lines, view) = minimap(
                area,
                editor,
                &theme,
                &text_system,
                (line_height, scroll.y, max_scroll_y, text_bounds.size.height),
                dragging,
            );
            rails.minimap = Some(rail);
            minimap_view = Some(view);
            Some(lines)
        } else {
            None
        };
        rails.max_scroll = max_scroll;
        let mut hitboxes = Vec::new();
        for area in [
            rails.vertical.map(|r| r.track),
            rails.horizontal.map(|r| r.track),
            rails.minimap.map(|r| r.bounds),
        ]
        .into_iter()
        .flatten()
        {
            hitboxes.push(window.insert_hitbox(area, HitboxBehavior::Normal));
        }

        let cursor_y = text_bounds.top() + line_height * cursor_line as f32 - scroll.y;
        let active_line = (selection.is_empty() && options.highlight_current_line).then(|| {
            fill(
                Bounds::from_corners(
                    point(bounds.left(), cursor_y),
                    point(text_bounds.right(), cursor_y + line_height),
                ),
                theme.active_line,
            )
        });
        let cursor = (focused && editor.cursor_on).then(|| {
            let origin = point(text_bounds.left() + cursor_x - scroll.x, cursor_y);
            match options.cursor_shape {
                CursorShape::Bar => {
                    fill(Bounds::new(origin, size(px(2.), line_height)), theme.cursor)
                }
                CursorShape::Block => fill(
                    Bounds::new(origin, size(digit_width, line_height)),
                    theme.cursor.opacity(0.5),
                ),
                CursorShape::Underline => fill(
                    Bounds::new(
                        point(origin.x, origin.y + line_height - px(2.)),
                        size(digit_width, px(2.)),
                    ),
                    theme.cursor,
                ),
            }
        });

        // selections were computed with the old scroll.x
        let dx = editor.scroll.x - scroll.x;
        if dx != px(0.) {
            for q in selections.iter_mut().chain(&mut search_matches) {
                q.bounds.origin.x += dx;
            }
        }

        // debugger: red dots on breakpoint lines, a yellow band where it stopped
        let path = editor.path();
        let dot = (line_height * 0.55).min(px(10.));
        let breakpoints = path
            .as_deref()
            .map(|p| crate::debugger::breakpoints(p, cx))
            .unwrap_or_default()
            .into_iter()
            .filter(|l| (first_line..last_line).contains(l))
            .map(|line| {
                let top = text_bounds.top() + line_height * line as f32 - scroll.y
                    + (line_height - dot) / 2.;
                fill(
                    Bounds::new(point(bounds.left() + px(6.), top), size(dot, dot)),
                    theme.error,
                )
                .corner_radii(dot / 2.)
            })
            .collect();
        let debug_line = path
            .as_deref()
            .and_then(|p| crate::debugger::stopped_line(p, cx))
            .filter(|l| (first_line..last_line).contains(l))
            .map(|line| {
                let top = text_bounds.top() + line_height * line as f32 - scroll.y;
                fill(
                    Bounds::new(
                        point(bounds.left(), top),
                        size(bounds.size.width, line_height),
                    ),
                    Hsla {
                        a: 0.22,
                        ..theme.search_match
                    },
                )
            });

        // git gutter: a thin bar at the left edge, a notch where lines were deleted
        let mut gutter_marks = Vec::new();
        for hunk in &editor.hunks {
            if hunk.lines.end < first_line || hunk.lines.start > last_line {
                continue;
            }
            let top = text_bounds.top() + line_height * hunk.lines.start as f32 - scroll.y;
            let (color, height, width) = match hunk.change {
                Change::Added => (
                    theme.git_added,
                    line_height * hunk.lines.len() as f32,
                    px(3.),
                ),
                Change::Modified => (
                    theme.git_modified,
                    line_height * hunk.lines.len() as f32,
                    px(3.),
                ),
                Change::Deleted => (theme.git_deleted, px(2.), px(8.)),
            };
            let top = if hunk.change == Change::Deleted {
                top - px(1.)
            } else {
                top
            };
            gutter_marks.push(fill(
                Bounds::new(point(bounds.left() + px(2.), top), size(width, height)),
                color,
            ));
        }

        PrepaintState {
            debug_line,
            breakpoints,
            blame,
            gutter_marks,
            line_height,
            text_bounds,
            scroll,
            first_line,
            lines,
            line_numbers,
            selections,
            search_matches,
            active_line,
            cursor,
            rails,
            scroll_target,
            minimap,
            minimap_view,
            scrollbars,
            hitboxes,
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
            if let Some(q) = prepaint.debug_line.take() {
                window.paint_quad(q);
            }
            for q in prepaint.breakpoints.drain(..) {
                window.paint_quad(q);
            }
            for q in prepaint.gutter_marks.drain(..) {
                window.paint_quad(q);
            }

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

            // clip so horizontally scrolled text doesn't draw over the gutter
            window.with_content_mask(
                Some(ContentMask {
                    bounds: text_bounds,
                }),
                |window| {
                    for q in prepaint.search_matches.drain(..) {
                        window.paint_quad(q);
                    }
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
                    if let Some((blame, at)) = prepaint.blame.take() {
                        let origin = point(at.x - scroll.x, at.y - scroll.y);
                        let _ = blame.paint(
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
            if let Some(map) = prepaint.rails.minimap {
                window.with_content_mask(Some(ContentMask { bounds: map.bounds }), |window| {
                    let (lines, top) = prepaint.minimap.take().unwrap_or_default();
                    for (line, shaped) in lines.iter() {
                        let _ = shaped.paint(
                            point(top.x, top.y + map.line_height * *line as f32),
                            map.line_height,
                            gpui::TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                    if let Some(view) = prepaint.minimap_view.take() {
                        window.paint_quad(view);
                    }
                });
            }
            for q in prepaint.scrollbars.drain(..) {
                window.paint_quad(q);
            }
        });
        for hitbox in &prepaint.hitboxes {
            window.set_cursor_style(CursorStyle::Arrow, hitbox);
        }

        let snapshot = LayoutSnapshot {
            text_bounds,
            line_height,
            scroll,
            first_line: prepaint.first_line,
            lines: std::mem::take(&mut prepaint.lines),
            rails: prepaint.rails,
        };
        let gliding = prepaint.scroll_target.is_some();
        let scroll_target = prepaint.scroll_target;
        self.editor.update(cx, |editor, _| {
            editor.scroll = scroll;
            editor.autoscroll = false;
            editor.layout = Some(snapshot);
            editor.scroll_target = scroll_target;
            editor.last_frame = Instant::now();
        });
        if gliding {
            window.request_animation_frame();
        }
    }
}

/// Thumbs for both directions; a direction with nothing to scroll gets none.
fn scrollbars(
    text: Bounds<Pixels>,
    scroll: Point<Pixels>,
    max: Point<Pixels>,
    dragging: bool,
    theme: &reicod_ui::Theme,
) -> (Rails, Vec<PaintQuad>) {
    let bar = px(SCROLLBAR_WIDTH);
    let color = Hsla {
        a: if dragging { 0.5 } else { 0.28 },
        ..theme.text_muted
    };
    let mut rails = Rails::default();
    let mut quads = Vec::new();
    // (track length, visible length, scroll, max) -> (thumb start, thumb length, ratio)
    let thumb = |track: Pixels, visible: Pixels, value: Pixels, max: Pixels| {
        let len = (track * (visible / (visible + max)))
            .max(px(24.))
            .min(track);
        let travel = track - len;
        let ratio = if travel > px(0.) { max / travel } else { 0. };
        (travel * (value / max), len, ratio)
    };
    if max.y > px(0.) {
        let track =
            Bounds::from_corners(point(text.right() - bar, text.top()), text.bottom_right());
        let (start, len, ratio) = thumb(track.size.height, text.size.height, scroll.y, max.y);
        let thumb = Bounds::new(
            point(track.left() + px(2.), track.top() + start),
            size(bar - px(4.), len),
        );
        quads.push(fill(thumb, color).corner_radii(px(3.)));
        rails.vertical = Some(Rail {
            track,
            thumb,
            ratio,
        });
    }
    if max.x > px(0.) {
        let right = text.right()
            - if rails.vertical.is_some() {
                bar
            } else {
                px(0.)
            };
        let track = Bounds::from_corners(
            point(text.left(), text.bottom() - bar),
            point(right, text.bottom()),
        );
        let (start, len, ratio) = thumb(track.size.width, text.size.width, scroll.x, max.x);
        let thumb = Bounds::new(
            point(track.left() + start, track.top() + px(2.)),
            size(len, bar - px(4.)),
        );
        quads.push(fill(thumb, color).corner_radii(px(3.)));
        rails.horizontal = Some(Rail {
            track,
            thumb,
            ratio,
        });
    }
    (rails, quads)
}

/// The whole file in tiny text, colored like the code, with the visible part
/// marked. `view` is (line height, scroll, max scroll, visible height).
fn minimap(
    area: Bounds<Pixels>,
    editor: &EditorView,
    theme: &reicod_ui::Theme,
    text_system: &gpui::WindowTextSystem,
    view: (Pixels, Pixels, Pixels, Pixels),
    dragging: bool,
) -> (MinimapRail, (ShapedLines, Point<Pixels>), PaintQuad) {
    let (line_height, scroll_y, max_scroll_y, visible) = view;
    let buffer = editor.state.buffer();
    let total = buffer.len_lines();
    let mlh = px(MINIMAP_LINE);
    // a minimap taller than the editor scrolls along with it
    let overflow = (mlh * total as f32 - area.size.height).max(px(0.));
    let offset = if max_scroll_y > px(0.) {
        overflow * (scroll_y / max_scroll_y).clamp(0., 1.)
    } else {
        px(0.)
    };
    let first = ((offset / mlh).floor() as usize).min(total);
    let last = (first + (area.size.height / mlh).ceil() as usize + 1).min(total);

    // shaping a few hundred lines is the slow part of a frame; most frames
    // (a blinking cursor, a hover) can reuse the last ones
    let mut cache = editor.minimap.borrow_mut();
    let fresh = cache.as_ref().is_some_and(|c| {
        (c.version, c.first, c.last) == (buffer.version(), first, last)
            && c.theme == theme.name
            && c.font == theme.buffer_font_family
    });
    if !fresh {
        *cache = Some(MinimapLines {
            version: buffer.version(),
            first,
            last,
            theme: theme.name.clone(),
            font: theme.buffer_font_family.clone(),
            lines: minimap_lines(editor, first..last, theme, text_system),
        });
    }
    let lines = cache.as_ref().map(|c| c.lines.clone()).unwrap_or_default();

    // the part of the file on screen
    let top = area.top() + mlh * (scroll_y / line_height) - offset;
    let height = mlh * (visible / line_height);
    let viewport = fill(
        Bounds::new(point(area.left(), top), size(area.size.width, height)),
        Hsla {
            a: if dragging { 0.12 } else { 0.07 },
            ..theme.text
        },
    );
    let ratio = if overflow > px(0.) {
        max_scroll_y / (area.size.height - height).max(px(1.))
    } else {
        line_height / mlh
    };
    (
        MinimapRail {
            bounds: area,
            offset,
            line_height: mlh,
            ratio,
        },
        (lines, point(area.left() + px(6.), area.top() - offset)),
        viewport,
    )
}

/// Shapes `range` for the minimap, skipping blank lines.
fn minimap_lines(
    editor: &EditorView,
    range: Range<usize>,
    theme: &reicod_ui::Theme,
    text_system: &gpui::WindowTextSystem,
) -> ShapedLines {
    let buffer = editor.state.buffer();
    let rope = buffer.rope();
    let font_size = px(MINIMAP_FONT);
    let buffer_font = font(theme.buffer_font_family.clone());
    let run = |len: usize, color: Hsla| TextRun {
        len,
        font: buffer_font.clone(),
        color: Hsla { a: 0.8, ..color },
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let bytes = rope.line_to_byte(range.start)..rope.line_to_byte(range.end);
    let highlights = editor
        .syntax
        .as_ref()
        .map(|s| s.highlights(rope, bytes))
        .unwrap_or_default();
    let mut lines = Vec::with_capacity(range.len());
    let mut next = 0;
    for line in range.clone() {
        // as much as fits, tabs as one space like the editor
        let text: String = buffer
            .line_text(line)
            .chars()
            .take(MINIMAP_COLUMNS)
            .map(|c| if c == '\t' { ' ' } else { c })
            .collect();
        if text.trim().is_empty() {
            continue;
        }
        let line_byte = rope.line_to_byte(line);
        let line_end = line_byte + text.len();
        while highlights
            .get(next)
            .is_some_and(|h| h.range.end <= line_byte)
        {
            next += 1;
        }
        let colors: Vec<_> = highlights[next..]
            .iter()
            .take_while(|h| h.range.start < line_end)
            .filter(|h| h.range.end > line_byte)
            .filter_map(|h| {
                let color = theme.syntax_color(h.id.name())?;
                Some((
                    h.range.start.max(line_byte) - line_byte..h.range.end.min(line_end) - line_byte,
                    color,
                ))
            })
            .collect();
        let runs = text_runs(text.len(), &colors, &[], &[], theme.text, &run);
        let shaped = text_system.shape_line(text.into(), font_size, &runs, None);
        lines.push((line, shaped));
    }
    lines.into()
}

// GPUI lays out lines in UTF-8 bytes, the core uses chars.

pub(super) fn char_to_byte(text: &str, col: usize) -> usize {
    text.char_indices()
        .nth(col)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

pub(super) fn byte_to_char(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].chars().count()
}

pub(crate) fn utf16_to_char_in(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.chars().enumerate() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16();
    }
    text.chars().count()
}

/// Splits a line into runs: syntax colors (sorted, non-overlapping), links drawn
/// over them, and underlines.
fn text_runs(
    len: usize,
    colors: &[(Range<usize>, Hsla)],
    links: &[(Range<usize>, Hsla)],
    underlines: &[Range<usize>],
    default: Hsla,
    run: &impl Fn(usize, Hsla) -> TextRun,
) -> Vec<TextRun> {
    let mut bounds = vec![0, len];
    for (range, _) in colors.iter().chain(links) {
        bounds.extend([range.start, range.end]);
    }
    for u in underlines {
        bounds.extend([u.start, u.end]);
    }
    bounds.sort_unstable();
    bounds.dedup();

    let mut runs = Vec::new();
    for pair in bounds.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start >= end || end > len {
            continue;
        }
        let covers = |(r, _): &&(Range<usize>, Hsla)| r.start <= start && end <= r.end;
        // minified files have thousands of colors on one line
        let color = links
            .iter()
            .find(covers)
            .or_else(|| {
                let ix = colors.partition_point(|(r, _)| r.end <= start);
                colors.get(ix).filter(covers)
            })
            .map_or(default, |(_, c)| *c);
        let mut text_run = run(end - start, color);
        if underlines.iter().any(|u| u.start <= start && end <= u.end) {
            text_run.underline = Some(UnderlineStyle {
                thickness: px(1.),
                color: Some(color),
                wavy: false,
            });
        }
        runs.push(text_run);
    }
    if runs.is_empty() {
        runs.push(run(0, default));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_win_over_syntax_colors() {
        let color = |h: f32| gpui::hsla(h, 1., 0.5, 1.);
        let run = |len: usize, color: Hsla| TextRun {
            len,
            font: font("x"),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let colors = [(0..4, color(0.1)), (6..10, color(0.2))];
        let links = [(2..8, color(0.3))];
        let underlines: Vec<_> = std::iter::once(2..8).collect();
        let runs = text_runs(12, &colors, &links, &underlines, color(0.9), &run);
        // a run may be split where a hidden color ends, so compare byte by byte
        let hues: Vec<_> = runs
            .iter()
            .flat_map(|r| std::iter::repeat_n(r.color.h, r.len))
            .collect();
        let expected = [
            0.1, 0.1, 0.3, 0.3, 0.3, 0.3, 0.3, 0.3, 0.2, 0.2, 0.9, 0.9f32,
        ];
        assert_eq!(hues, expected);
        assert!(runs[1].underline.is_some() && runs[0].underline.is_none());
    }
}
