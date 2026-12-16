//! A search box over a list, used by the command palette and Ctrl+P.

use crate::i18n::t;
use gpui::{
    actions, div, prelude::*, px, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, HighlightStyle, ScrollHandle, SharedString, StyledText, Subscription, Window,
};
use reicod_ui::theme;
use reicod_workspace::fuzzy;

use crate::text_input::{TextInput, TextInputEvent};

actions!(picker, [SelectNext, SelectPrev, Confirm, Dismiss]);

pub const KEY_CONTEXT: &str = "Picker";
const MAX_RESULTS: usize = 200;

#[derive(Clone)]
pub struct PickerItem {
    /// What the query is matched against and what's shown.
    pub label: SharedString,
    /// Shown dimmed after the label (a folder, a description).
    pub detail: Option<SharedString>,
    /// Shown on the right, e.g. a key binding.
    pub hint: Option<SharedString>,
}

pub enum PickerEvent {
    /// Index into the items passed to `Picker::new`.
    Confirmed(usize),
    Dismissed,
}

impl EventEmitter<PickerEvent> for Picker {}

pub struct Picker {
    input: Entity<TextInput>,
    items: Vec<PickerItem>,
    matches: Vec<fuzzy::Match>,
    selected: usize,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl Picker {
    pub fn new(placeholder: &str, items: Vec<PickerItem>, cx: &mut Context<Self>) -> Self {
        let placeholder = SharedString::from(placeholder.to_owned());
        let input = cx.new(|cx| TextInput::new(placeholder, cx));
        let subscription = cx.subscribe(&input, |this, _, event, cx| match event {
            TextInputEvent::Changed => this.update_matches(cx),
        });
        let mut this = Self {
            input,
            items,
            matches: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        this.update_matches(cx);
        this
    }

    fn update_matches(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).text();
        let labels: Vec<&str> = self.items.iter().map(|i| i.label.as_ref()).collect();
        self.matches = fuzzy::search(&query, &labels, MAX_RESULTS);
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
        if !self.matches.is_empty() {
            self.select((self.selected + 1) % self.matches.len(), cx);
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        if !self.matches.is_empty() {
            let len = self.matches.len();
            self.select((self.selected + len - 1) % len, cx);
        }
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = self.matches.get(self.selected) {
            cx.emit(PickerEvent::Confirmed(m.index));
        }
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PickerEvent::Dismissed);
    }

    fn render_row(&self, row: usize, m: &fuzzy::Match, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let item = &self.items[m.index];
        let selected = row == self.selected;

        // char positions -> byte ranges for the bold matched letters
        let label = item.label.clone();
        let char_bytes: Vec<(usize, usize)> = label
            .char_indices()
            .map(|(b, c)| (b, b + c.len_utf8()))
            .collect();
        let bold = HighlightStyle {
            color: Some(theme.text_accent),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };
        let highlights: Vec<_> = m
            .positions
            .iter()
            .filter_map(|&p| char_bytes.get(p).map(|&(s, e)| (s..e, bold)))
            .collect();

        div()
            .id(row)
            .px_3()
            .py_1()
            .mx_1()
            .rounded_md()
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .when(selected, |el| el.bg(theme.element_selected))
            .when(!selected, |el| el.hover(|el| el.bg(theme.element_hover)))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.text)
                    .child(StyledText::new(label).with_highlights(highlights)),
            )
            .children(item.detail.clone().map(|detail| {
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(detail)
            }))
            .when(item.detail.is_none(), |el| el.child(div().flex_1()))
            .children(item.hint.clone().map(|hint| {
                div()
                    .flex_none()
                    .px_1()
                    .rounded_sm()
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(hint)
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select(row, cx);
                this.confirm(&Confirm, window, cx);
            }))
    }
}

impl Focusable for Picker {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let rows: Vec<_> = self
            .matches
            .clone()
            .iter()
            .enumerate()
            .map(|(row, m)| self.render_row(row, m, cx).into_any_element())
            .collect();

        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::dismiss))
            .on_mouse_down_out(
                cx.listener(|this, _, window, cx| this.dismiss(&Dismiss, window, cx)),
            )
            .w(px(600.))
            .flex()
            .flex_col()
            .bg(theme.panel_background)
            .border_1()
            .border_color(theme.border)
            .rounded_lg()
            .shadow_lg()
            .overflow_hidden()
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(self.input.clone()),
            )
            .child(
                div()
                    .id("picker-results")
                    .max_h(px(420.))
                    .py_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows)
                    .when(self.matches.is_empty(), |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_color(theme.text_muted)
                                .child(t("Ничего не найдено", "No matches")),
                        )
                    }),
            )
    }
}
