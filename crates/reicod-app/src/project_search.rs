//! Ctrl+Shift+F: one search over the whole folder, notes and code together.
//! It searches as you type, in the background, and Enter opens the line.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    div, prelude::*, px, App, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    HighlightStyle, ScrollHandle, SharedString, StyledText, Subscription, Task, Window,
};
use reicod_ui::theme;
use reicod_workspace::project_search::{self, Query, Results};

use crate::i18n::t;
use crate::picker::{Confirm, Dismiss, SelectNext, SelectPrev, KEY_CONTEXT};
use crate::text_input::{TextInput, TextInputEvent};

/// Hits shown at most; past it the search says there are more.
const LIMIT: usize = 2_000;
const DEBOUNCE: Duration = Duration::from_millis(150);

pub enum ProjectSearchEvent {
    Open { path: PathBuf, line: usize },
    Dismissed,
}

impl EventEmitter<ProjectSearchEvent> for ProjectSearch {}

pub struct ProjectSearch {
    input: Entity<TextInput>,
    root: PathBuf,
    files: Arc<Vec<String>>,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    results: Results,
    error: Option<String>,
    searching: bool,
    selected: usize,
    scroll: ScrollHandle,
    cancel: Arc<AtomicBool>,
    _search: Option<Task<()>>,
    _subscription: Subscription,
}

impl ProjectSearch {
    /// `query` comes in selected, so typing replaces it.
    pub fn new(
        root: PathBuf,
        files: Arc<Vec<String>>,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input =
                TextInput::translated("Искать в коде и заметках…", "Search code and notes…", cx);
            input.set_text(query, cx);
            input
        });
        let subscription =
            cx.subscribe(&input, |this, _, _: &TextInputEvent, cx| this.schedule(cx));
        let search = &crate::settings::get(cx).search;
        let mut this = Self {
            input,
            root,
            files,
            case_sensitive: search.case_sensitive,
            whole_word: search.whole_word,
            regex: search.regex,
            results: Results::default(),
            error: None,
            searching: false,
            selected: 0,
            scroll: ScrollHandle::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            _search: None,
            _subscription: subscription,
        };
        this.schedule(cx);
        this
    }

    fn query(&self, cx: &App) -> Query {
        Query {
            text: self.input.read(cx).text(),
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            regex: self.regex,
        }
    }

    /// Starts a new search shortly; the one running is told to stop.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel.clone();
        let regex = match self.query(cx).build() {
            Ok(Some(regex)) => regex,
            Ok(None) => {
                self.results = Results::default();
                self.error = None;
                self.searching = false;
                self._search = None;
                cx.notify();
                return;
            }
            Err(_) => {
                self.error = Some(t("ошибка в regex", "invalid regex").into());
                self.searching = false;
                self._search = None;
                cx.notify();
                return;
            }
        };
        self.error = None;
        self.searching = true;
        cx.notify();
        let (root, files) = (self.root.clone(), self.files.clone());
        self._search = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let results = cx
                .background_spawn(async move {
                    project_search::search(&root, &files, &regex, LIMIT, &cancel)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.results = results;
                this.searching = false;
                this.selected = 0;
                this.scroll.scroll_to_item(0);
                cx.notify();
            });
        }));
    }

    fn toggle(&mut self, which: u8, cx: &mut Context<Self>) {
        match which {
            0 => self.case_sensitive = !self.case_sensitive,
            1 => self.whole_word = !self.whole_word,
            _ => self.regex = !self.regex,
        }
        self.schedule(cx);
    }

    /// Row of hit `ix` in the list, counting the file headers above it.
    fn row_of(&self, ix: usize) -> usize {
        let hits = &self.results.hits;
        let headers = hits[..=ix.min(hits.len().saturating_sub(1))]
            .iter()
            .enumerate()
            .filter(|(i, h)| *i == 0 || hits[i - 1].path != h.path)
            .count();
        ix + headers
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = ix;
        self.scroll.scroll_to_item(self.row_of(ix));
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let len = self.results.hits.len();
        if len > 0 {
            self.select((self.selected + 1) % len, cx);
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        let len = self.results.hits.len();
        if len > 0 {
            self.select((self.selected + len - 1) % len, cx);
        }
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.results.hits.get(self.selected) {
            cx.emit(ProjectSearchEvent::Open {
                path: self.root.join(&hit.path),
                line: hit.line,
            });
        }
    }

    fn dismiss(&mut self, _: &Dismiss, _: &mut Window, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        cx.emit(ProjectSearchEvent::Dismissed);
    }

    fn status(&self) -> String {
        if let Some(error) = &self.error {
            return error.clone();
        }
        if self.searching {
            return t("Ищем…", "Searching…").into();
        }
        let n = self.results.hits.len();
        let files = self.results.files;
        let more = if self.results.truncated { "+" } else { "" };
        crate::tr!(
            "{n}{more} совпадений в файлах: {files}",
            "{n}{more} matches in {files} files",
            "{n}{more} збігів у файлах: {files}"
        )
    }
}

impl Focusable for ProjectSearch {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for ProjectSearch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let accent = HighlightStyle {
            color: Some(theme.text_accent),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        };

        let toggle =
            |id: &'static str, label: &'static str, tip: &'static str, on: bool, which: u8| {
                div()
                    .id(id)
                    .px_1p5()
                    .py_0p5()
                    .rounded_md()
                    .text_xs()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if on {
                        theme.text_accent.opacity(0.6)
                    } else {
                        gpui::transparent_black()
                    })
                    .text_color(if on {
                        theme.text_accent
                    } else {
                        theme.text_muted
                    })
                    .hover(|el| el.bg(theme.element_hover))
                    .tooltip(crate::tooltip::Tooltip::text(tip, None))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(which, cx)))
            };

        let mut rows = Vec::new();
        let hits = &self.results.hits;
        for (ix, hit) in hits.iter().enumerate() {
            if ix == 0 || hits[ix - 1].path != hit.path {
                let (dir, name) = match hit.path.rsplit_once('/') {
                    Some((dir, name)) => (dir.to_owned(), name.to_owned()),
                    None => (String::new(), hit.path.clone()),
                };
                let note = project_search::is_note(&hit.path);
                rows.push(
                    div()
                        .px_3()
                        .pt_2()
                        .pb_0p5()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(div().text_xs().text_color(theme.text_muted).child(dir))
                        .when(note, |el| {
                            el.child(
                                div()
                                    .px_1()
                                    .rounded_sm()
                                    .text_xs()
                                    .text_color(theme.text_accent)
                                    .border_1()
                                    .border_color(theme.text_accent.opacity(0.4))
                                    .child(t("заметка", "note")),
                            )
                        })
                        .into_any_element(),
                );
            }
            let selected = ix == self.selected;
            let highlights: Vec<_> = hit.ranges.iter().map(|r| (r.clone(), accent)).collect();
            rows.push(
                div()
                    .id(("search-hit", ix))
                    .mx_1()
                    .px_3()
                    .py_0p5()
                    .rounded_md()
                    .flex()
                    .gap_3()
                    .cursor_pointer()
                    .when(selected, |el| el.bg(theme.element_selected))
                    .when(!selected, |el| el.hover(|el| el.bg(theme.element_hover)))
                    .child(
                        div()
                            .w(px(40.))
                            .flex_none()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child((hit.line + 1).to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(theme.buffer_font_family.clone())
                            .text_sm()
                            .child(
                                StyledText::new(SharedString::from(hit.preview.clone()))
                                    .with_highlights(highlights),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(ix, cx);
                        this.confirm(&Confirm, window, cx);
                    }))
                    .into_any_element(),
            );
        }

        let empty = !self.searching && self.error.is_none() && hits.is_empty();
        let typed = !self.input.read(cx).text().is_empty();
        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::dismiss))
            .on_mouse_down_out(
                cx.listener(|this, _, window, cx| this.dismiss(&Dismiss, window, cx)),
            )
            .w(px(760.))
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
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(div().flex_1().child(self.input.clone()))
                    .child(toggle(
                        "ps-case",
                        "Aa",
                        t("С учётом регистра", "Match case"),
                        self.case_sensitive,
                        0,
                    ))
                    .child(toggle(
                        "ps-word",
                        "ab",
                        t("Слово целиком", "Whole word"),
                        self.whole_word,
                        1,
                    ))
                    .child(toggle(
                        "ps-regex",
                        ".*",
                        t("Регулярные выражения", "Regular expressions"),
                        self.regex,
                        2,
                    )),
            )
            .when(typed, |el| {
                el.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .text_color(if self.error.is_some() {
                            theme.error
                        } else {
                            theme.text_muted
                        })
                        .child(self.status()),
                )
            })
            .child(
                div()
                    .id("project-search-results")
                    .max_h(px(480.))
                    .pb_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows)
                    .when(empty && typed, |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_2()
                                .text_color(theme.text_muted)
                                .child(t("Ничего не найдено", "No matches")),
                        )
                    })
                    .when(!typed, |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_3()
                                .text_sm()
                                .text_color(theme.text_muted)
                                .child(t(
                                    "Ищет по всем файлам папки: сначала заметки, потом код.",
                                    "Searches every file of the folder: notes first, then code.",
                                )),
                        )
                    }),
            )
    }
}
