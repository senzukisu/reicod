//! Find and replace bar shown above an editor (Ctrl+F, Ctrl+H).

use crate::i18n::t;
use gpui::{
    actions, div, prelude::*, px, App, Context, Entity, FocusHandle, Focusable, SharedString,
    Subscription, WeakEntity, Window,
};
use reicod_editor::SearchQuery;
use reicod_ui::theme;

use crate::editor_view::EditorView;
use crate::text_input::{TextInput, TextInputEvent};

actions!(
    find_bar,
    [
        SelectNextMatch,
        SelectPrevMatch,
        CloseFindBar,
        ToggleCaseSensitive,
        ToggleWholeWord,
        ToggleRegex,
        ReplaceNext,
        ReplaceAll
    ]
);

pub const KEY_CONTEXT: &str = "FindBar";
/// Around the replace field, so Enter there replaces instead of searching.
pub const REPLACE_CONTEXT: &str = "ReplaceField";

pub struct FindBar {
    editor: WeakEntity<EditorView>,
    query: Entity<TextInput>,
    replace: Entity<TextInput>,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    show_replace: bool,
    _subscriptions: Vec<Subscription>,
}

impl FindBar {
    pub fn new(
        editor: WeakEntity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| TextInput::translated("Найти", "Find", cx));
        let replace = cx.new(|cx| TextInput::translated("Заменить", "Replace", cx));
        let mut subscriptions =
            vec![
                cx.subscribe_in(&query, window, |this, _, event, window, cx| match event {
                    TextInputEvent::Changed => this.search_changed(window, cx),
                }),
            ];
        if let Some(editor) = editor.upgrade() {
            subscriptions.push(cx.observe(&editor, |_, _, cx| cx.notify()));
        }
        let defaults = crate::settings::get(cx).search.clone();
        Self {
            editor,
            query,
            replace,
            case_sensitive: defaults.case_sensitive,
            whole_word: defaults.whole_word,
            regex: defaults.regex,
            show_replace: false,
            _subscriptions: subscriptions,
        }
    }

    /// Called from inside the editor's update, so it must not touch the editor.
    pub fn show(
        &mut self,
        prefill: Option<String>,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_replace |= replace;
        if let Some(text) = prefill {
            self.query.update(cx, |q, cx| q.set_text(&text, cx));
        } else {
            self.query.update(cx, |q, cx| q.set_text(&q.text(), cx));
        }
        let focus = if replace && !self.query.read(cx).text().is_empty() {
            &self.replace
        } else {
            &self.query
        };
        focus.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub fn query(&self, cx: &App) -> SearchQuery {
        let text = self.query.read(cx).text();
        // smartcase: a capital letter in the query means "match case"
        let smart =
            crate::settings::get(cx).search.smartcase && text.chars().any(char::is_uppercase);
        SearchQuery {
            text,
            case_sensitive: self.case_sensitive || smart,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }

    fn push_query(&self, cx: &mut Context<Self>) {
        let query = self.query(cx);
        if let Some(editor) = self.editor.upgrade() {
            editor.update(cx, |editor, cx| editor.set_search_query(query, cx));
        }
    }

    /// Typing jumps to the first match from where the search started.
    fn search_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.push_query(cx);
        self.with_editor(window, cx, |e, window, cx| {
            e.select_match(true, true, window, cx)
        });
    }

    fn with_editor(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut EditorView, &mut Window, &mut Context<EditorView>),
    ) {
        if let Some(editor) = self.editor.upgrade() {
            editor.update(cx, |editor, cx| f(editor, window, cx));
        }
    }

    fn select_next(&mut self, _: &SelectNextMatch, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, |e, window, cx| {
            e.select_match(true, false, window, cx)
        });
    }

    fn select_prev(&mut self, _: &SelectPrevMatch, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, |e, window, cx| {
            e.select_match(false, false, window, cx)
        });
    }

    fn close(&mut self, _: &CloseFindBar, window: &mut Window, cx: &mut Context<Self>) {
        self.with_editor(window, cx, |e, window, cx| e.close_find_bar(window, cx));
    }

    fn toggle(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self)) {
        f(self);
        self.push_query(cx);
        cx.notify();
    }

    fn toggle_case(&mut self, _: &ToggleCaseSensitive, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle(cx, |this| this.case_sensitive ^= true);
    }

    fn toggle_word(&mut self, _: &ToggleWholeWord, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle(cx, |this| this.whole_word ^= true);
    }

    fn toggle_regex(&mut self, _: &ToggleRegex, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle(cx, |this| this.regex ^= true);
    }

    fn replace_next(&mut self, _: &ReplaceNext, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.replace.read(cx).text();
        self.with_editor(window, cx, |e, window, cx| {
            e.replace_next(&text, window, cx)
        });
    }

    fn replace_all(&mut self, _: &ReplaceAll, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.replace.read(cx).text();
        self.with_editor(window, cx, |e, window, cx| {
            e.replace_all(&text, window, cx);
        });
    }

    fn render_toggle(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        action: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .id(id)
            .px_1()
            .h(px(22.))
            .min_w(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .text_xs()
            .cursor_pointer()
            .text_color(if on { theme.text } else { theme.text_muted })
            .when(on, |el| el.bg(theme.element_selected))
            .hover(|el| el.bg(theme.element_hover))
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
    }

    fn render_button(
        &self,
        id: &'static str,
        label: &'static str,
        action: fn(&mut Self, &mut Window, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .id(id)
            .px_2()
            .h(px(22.))
            .flex()
            .items_center()
            .rounded_sm()
            .text_xs()
            .cursor_pointer()
            .text_color(theme.text)
            .hover(|el| el.bg(theme.element_hover))
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| action(this, window, cx)))
    }

    fn field(&self, input: &Entity<TextInput>, error: bool, cx: &App) -> gpui::Div {
        let theme = theme(cx);
        div()
            .w(px(300.))
            .h(px(26.))
            .px_2()
            .flex()
            .items_center()
            .gap_1()
            .rounded_md()
            .border_1()
            .border_color(if error { theme.error } else { theme.border })
            .bg(theme.editor_background)
            .child(div().flex_1().min_w_0().child(input.clone()))
    }
}

impl Focusable for FindBar {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

impl Render for FindBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let (status, error) = match self.editor.upgrade() {
            Some(editor) => {
                let search = editor.read(cx).search_state();
                let status: SharedString = match (&search.error, search.matches.len()) {
                    (Some(_), _) => t("ошибка в regex", "invalid regex").into(),
                    _ if self.query.read(cx).text().is_empty() => "".into(),
                    (None, 0) => t("нет совпадений", "no matches").into(),
                    (None, n) => match search.active {
                        Some(ix) => {
                            let ix = ix + 1;
                            crate::tr!("{ix} из {n}", "{ix} of {n}", "{ix} з {n}").into()
                        }
                        None => crate::tr!("найдено: {n}", "{n} found", "знайдено: {n}").into(),
                    },
                };
                (status, search.error.is_some())
            }
            None => ("".into(), false),
        };

        let find_row = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                self.field(&self.query, error, cx)
                    .child(self.render_toggle(
                        "case",
                        "Aa",
                        self.case_sensitive,
                        |t, w, cx| t.toggle_case(&ToggleCaseSensitive, w, cx),
                        cx,
                    ))
                    .child(self.render_toggle(
                        "word",
                        "ab",
                        self.whole_word,
                        |t, w, cx| t.toggle_word(&ToggleWholeWord, w, cx),
                        cx,
                    ))
                    .child(self.render_toggle(
                        "regex",
                        ".*",
                        self.regex,
                        |t, w, cx| t.toggle_regex(&ToggleRegex, w, cx),
                        cx,
                    )),
            )
            .child(self.render_button(
                "prev",
                "↑",
                |t, w, cx| t.select_prev(&SelectPrevMatch, w, cx),
                cx,
            ))
            .child(self.render_button(
                "next",
                "↓",
                |t, w, cx| t.select_next(&SelectNextMatch, w, cx),
                cx,
            ))
            .child(
                div()
                    .min_w(px(110.))
                    .text_xs()
                    .text_color(if error { theme.error } else { theme.text_muted })
                    .child(status),
            )
            .child(div().flex_1())
            .child(self.render_button("close", "✕", |t, w, cx| t.close(&CloseFindBar, w, cx), cx));

        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::toggle_case))
            .on_action(cx.listener(Self::toggle_word))
            .on_action(cx.listener(Self::toggle_regex))
            .on_action(cx.listener(Self::replace_next))
            .on_action(cx.listener(Self::replace_all))
            .flex_none()
            .px_3()
            .py_1p5()
            .flex()
            .flex_col()
            .gap_1p5()
            .bg(theme.panel_background)
            .border_b_1()
            .border_color(theme.border)
            .text_size(px(theme.ui_font_size))
            .child(find_row)
            .when(self.show_replace, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            self.field(&self.replace, false, cx)
                                .key_context(REPLACE_CONTEXT),
                        )
                        .child(self.render_button(
                            "replace-next",
                            t("Заменить", "Replace"),
                            |t, w, cx| t.replace_next(&ReplaceNext, w, cx),
                            cx,
                        ))
                        .child(self.render_button(
                            "replace-all",
                            t("Заменить все", "Replace all"),
                            |t, w, cx| t.replace_all(&ReplaceAll, w, cx),
                            cx,
                        )),
                )
            })
    }
}
