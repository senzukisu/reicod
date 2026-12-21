//! Settings window, laid out like Zed's: searchable page tree on the left,
//! sections of rows on the right. Every control writes straight to settings.toml.

use crate::i18n::t;
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{
    actions, anchored, deferred, div, prelude::*, px, size, uniform_list, AnyElement, App, Bounds,
    ClickEvent, Context, ElementId, Entity, FocusHandle, Focusable, Global, ScrollHandle,
    ScrollStrategy, SharedString, Subscription, TitlebarOptions, UniformListScrollHandle, Window,
    WindowBounds, WindowControlArea, WindowHandle, WindowOptions,
};
use reicod_settings::{
    Autosave, Changes, CursorShape, KeyStatus, Provider, Settings, TerminalCursor, ThemeMode,
    WorkingDirectory, AUTOSAVE_DELAY_RANGE, FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, SCROLLBACK_RANGE,
    TAB_SIZE_RANGE,
};
use reicod_syntax::LanguageRegistry;
use reicod_ui::{theme, Theme};

use crate::settings;
use crate::text_input::{TextInput, TextInputEvent};
use crate::title_bar;
use crate::workspace::Workspace;
use crate::VERSION;

mod controls;
mod pages;

use crate::assets::icon;
use controls::*;

actions!(
    settings_window,
    [
        /// Clears the search, then closes the window.
        Back,
        FocusSearch,
        NextPage,
        PreviousPage,
    ]
);

pub const KEY_CONTEXT: &str = "Settings";

/// The page to open on: the one looked at last.
static LAST_PAGE: AtomicUsize = AtomicUsize::new(0);

const FONT_DROPDOWNS: [&str; 3] = ["ui-font", "editor-font", "terminal-font"];

struct OpenSettingsWindow(WindowHandle<SettingsWindow>);

impl Global for OpenSettingsWindow {}

pub const KEYMAP_PAGE: usize = 2;
const LANGUAGES_PAGE: usize = 4;
pub const EXTENSIONS_PAGE: usize = 9;
/// Index of the About page.
pub const ABOUT_PAGE: usize = 12;
const PAGE_COUNT: usize = 13;

pub fn open(workspace: WindowHandle<Workspace>, cx: &mut App) {
    open_page(workspace, None, cx);
}

/// Opens the settings window (or brings it forward) on `page`.
pub fn open_page(workspace: WindowHandle<Workspace>, page: Option<usize>, cx: &mut App) {
    if let Some(OpenSettingsWindow(handle)) = cx.try_global::<OpenSettingsWindow>() {
        let handle = *handle;
        if handle
            .update(cx, |this, window, cx| {
                if let Some(page) = page {
                    this.go_to(page, None, cx);
                }
                window.activate_window();
            })
            .is_ok()
        {
            return;
        }
    }

    let bounds = Bounds::centered(None, size(px(1000.), px(720.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(t("Настройки — ReiCod", "Settings — ReiCod").into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(size(px(700.), px(460.))),
        ..Default::default()
    };
    let window = cx.open_window(options, move |window, cx| {
        cx.new(|cx| {
            let mut this = SettingsWindow::new(workspace, window, cx);
            if let Some(page) = page {
                this.page = page;
            }
            this
        })
    });
    cx.spawn(async move |cx| {
        let handle = window.await?;
        cx.update(|cx| cx.set_global(OpenSettingsWindow(handle)));
        anyhow::Ok(())
    })
    .detach_and_log_err(cx);
}

/// A page of the nav tree.
struct Page {
    /// Shown under the title, for pages that aren't just rows (About).
    hero: Option<AnyElement>,
    title: &'static str,
    sections: Vec<Section>,
}

impl Page {
    /// Its place among the children of the page: after the title and the hero.
    fn first_section(&self) -> usize {
        1 + self.hero.is_some() as usize
    }
}

struct Section {
    title: SharedString,
    rows: Vec<Row>,
}

struct Row {
    title: SharedString,
    description: Option<SharedString>,
    control: AnyElement,
    /// What it changes in settings.toml, like `["editor", "font_size"]`.
    keys: Vec<Vec<String>>,
}

impl Row {
    fn new(title: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            title: title.into(),
            description: None,
            control: control.into_any_element(),
            keys: Vec::new(),
        }
    }

    /// Lets the row be reset and found by the name of its key.
    fn key(mut self, key: &[&str]) -> Self {
        self.keys.push(path(key));
        self
    }

    fn is_changed(&self, changes: &Changes) -> bool {
        self.keys.iter().any(|key| changes.contains(key))
    }

    fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// What the search looks through, in lower case.
    fn haystack(&self, page: &str, section: &str) -> String {
        let mut text = format!("{page}\n{section}\n{}\n", self.title);
        text.push_str(self.description.as_deref().unwrap_or_default());
        for key in &self.keys {
            text.push('\n');
            text.push_str(&key.join("."));
        }
        text.to_lowercase()
    }
}

/// Every word of the query is somewhere in the text, in any order.
fn matches(haystack: &str, query: &str) -> bool {
    query.split_whitespace().all(|word| haystack.contains(word))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FontTarget {
    Ui,
    Editor,
    Terminal,
}

impl FontTarget {
    fn path(self) -> [&'static str; 2] {
        match self {
            FontTarget::Ui => ["ui", "font_family"],
            FontTarget::Editor => ["editor", "font_family"],
            FontTarget::Terminal => ["terminal", "font_family"],
        }
    }
}

pub struct SettingsWindow {
    focus_handle: FocusHandle,
    workspace: WindowHandle<Workspace>,
    search: Entity<TextInput>,
    page: usize,
    /// A language opened from Languages → Configure.
    language: Option<String>,
    /// The sections of the current page are hidden in the list.
    folded: bool,
    /// The section picked in the list, until the page is scrolled by hand.
    section: Option<usize>,
    scroll_to_section: Option<usize>,
    /// Show only what differs from the defaults.
    only_changed: bool,
    open_dropdown: Option<&'static str>,
    font_filter: Entity<TextInput>,
    fonts: Vec<SharedString>,
    fonts_scroll: UniformListScrollHandle,
    /// Explorer menu as it is in the registry, read once when the window opens.
    explorer: reicod_explorer::Targets,
    /// One text field per `[discord]` template.
    discord: Vec<(&'static str, Entity<TextInput>)>,
    /// Writes the Discord fields once typing pauses.
    discord_save: Option<gpui::Task<()>>,
    content_scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindow {
    fn new(
        workspace: WindowHandle<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::translated("Поиск настроек…", "Search settings…", cx));
        let subscription = cx.subscribe(&search, |this, _, _: &TextInputEvent, cx| {
            this.open_dropdown = None;
            this.content_scroll.set_offset(Default::default());
            cx.notify();
        });
        search.focus_handle(cx).focus(window, cx);

        let font_filter = cx.new(|cx| TextInput::translated("Найти шрифт…", "Find a font…", cx));
        let mut subscriptions = vec![
            subscription,
            cx.subscribe(&font_filter, |_, _, _: &TextInputEvent, cx| cx.notify()),
            // closed before the typing pause ran out
            cx.on_release(|this, cx| {
                if this.discord_save.take().is_some() {
                    this.save_discord(cx);
                }
            }),
        ];
        let current = settings::get(cx).discord.clone();
        let discord: Vec<_> = crate::discord::FIELDS
            .iter()
            .map(|&name| {
                let default = crate::discord::default_text(name);
                let placeholder = if default.is_empty() {
                    t("пусто", "empty")
                } else {
                    default
                };
                let input = cx.new(|cx| {
                    let mut input = TextInput::new(placeholder, cx);
                    // only what the user set; the default shows as the placeholder
                    let set = crate::discord::field(&current, name);
                    if set != default {
                        input.set_text(&set, cx);
                    }
                    input
                });
                subscriptions.push(cx.subscribe(&input, |this, _, _: &TextInputEvent, cx| {
                    // every key would rewrite settings.toml and reload everything
                    this.discord_save = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(400))
                            .await;
                        let _ = this.update(cx, |this, cx| this.save_discord(cx));
                    }));
                }));
                (name, input)
            })
            .collect();

        let mut fonts: Vec<SharedString> = cx
            .text_system()
            .all_font_names()
            .into_iter()
            .filter(|name| !name.starts_with('.') && !name.starts_with('@'))
            .map(SharedString::from)
            .collect();
        fonts.sort_by_key(|f| f.to_lowercase());
        fonts.dedup();

        Self {
            focus_handle: cx.focus_handle(),
            workspace,
            search,
            page: LAST_PAGE.load(Ordering::Relaxed),
            language: None,
            folded: false,
            section: None,
            scroll_to_section: None,
            only_changed: false,
            open_dropdown: None,
            font_filter,
            fonts,
            fonts_scroll: UniformListScrollHandle::new(),
            explorer: reicod_explorer::current(),
            discord,
            discord_save: None,
            content_scroll: ScrollHandle::new(),
            _subscriptions: {
                subscriptions
                    .push(cx.observe(&crate::updater::updater(cx), |_, _, cx| cx.notify()));
                subscriptions
            },
        }
    }

    /// Writes every Discord field: empty means "use the default".
    fn save_discord(&mut self, cx: &mut App) {
        self.discord_save = None;
        let values: Vec<(&'static str, String)> = self
            .discord
            .iter()
            .map(|(name, input)| (*name, input.read(cx).text()))
            .collect();
        settings::update(cx, |f| {
            for (name, text) in &values {
                if text.is_empty() {
                    f.remove(&["discord", name]);
                } else {
                    f.set(&["discord", name], text.as_str());
                }
            }
        });
    }

    fn open_settings_file(&self, cx: &mut App) {
        let _ = self.workspace.update(cx, |workspace, window, cx| {
            workspace.open_settings_in_editor(window, cx);
            window.activate_window();
        });
    }

    fn query(&self, cx: &App) -> String {
        self.search.read(cx).text().trim().to_lowercase()
    }

    fn go_to(&mut self, page: usize, section: Option<usize>, cx: &mut Context<Self>) {
        LAST_PAGE.store(page, Ordering::Relaxed);
        self.page = page;
        self.language = None;
        self.only_changed = false;
        self.open_dropdown = None;
        self.search.update(cx, |input, cx| input.clear(cx));
        self.section = section;
        self.scroll_to_section = section;
        if section.is_none() {
            self.content_scroll.set_offset(Default::default());
        }
        cx.notify();
    }

    // --- keys ---

    fn back(&mut self, _: &Back, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_dropdown.take().is_some() {
            cx.notify();
        } else if self.only_changed || !self.query(cx).is_empty() {
            self.go_to(self.page, None, cx);
        } else if self.language.take().is_some() {
            cx.notify();
        } else {
            window.remove_window();
        }
    }

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dropdown = None;
        self.search.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// `↑` and `↓` walk the pages, but only from the search field.
    fn step_page(&mut self, forward: bool, window: &Window, cx: &mut Context<Self>) {
        if !self.search.focus_handle(cx).is_focused(window) || !self.query(cx).is_empty() {
            return;
        }
        let step = if forward { 1 } else { PAGE_COUNT - 1 };
        self.folded = false;
        self.go_to((self.page + step) % PAGE_COUNT, None, cx);
    }

    // --- pages ---

    fn pages(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<Page> {
        vec![
            self.general_page(s, cx),
            self.appearance_page(s, cx),
            self.keymap_page(s, cx),
            self.editor_page(s, cx),
            self.languages_page(s, cx),
            self.search_page(s, cx),
            self.layout_page(s, cx),
            self.terminal_page(s, cx),
            self.git_page(s, cx),
            self.extensions_page(cx),
            self.ai_page(s, cx),
            self.discord_page(s, cx),
            self.about_page(cx),
        ]
    }

    fn render_title_bar(&self, window: &mut Window, cx: &App) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .h(px(title_bar::HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .bg(theme.title_bar_background)
            .child(
                div()
                    .id("settings-drag")
                    .flex_1()
                    .h_full()
                    .pl_4()
                    .flex()
                    .items_center()
                    .text_color(theme.text_muted)
                    .window_control_area(WindowControlArea::Drag)
                    .child(t("Настройки", "Settings")),
            )
            .child(title_bar::window_buttons(window, cx))
    }

    fn render_nav(
        &self,
        pages: &[Page],
        hits: Option<&[usize]>,
        changed: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx).clone();
        let searching = !self.query(cx).is_empty();
        let search = div()
            .h(px(32.))
            .mb_2()
            .px_2()
            .flex()
            .items_center()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(icon("search", 13., theme.text_muted))
            .child(div().flex_1().h(px(20.)).child(self.search.clone()))
            .when(searching, |el| {
                el.child(
                    div()
                        .id("clear-search")
                        .p_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|el| el.bg(theme.element_hover))
                        .child(icon("close", 11., theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.search.update(cx, |input, cx| input.clear(cx))
                        })),
                )
            });
        let only_changed = self.only_changed;
        let changed = div()
            .id("only-changed")
            .h(px(28.))
            .mb_1()
            .px_2()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .rounded_md()
            .cursor_pointer()
            .text_color(if only_changed {
                theme.text
            } else {
                theme.text_muted
            })
            .when(only_changed, |el| el.bg(theme.element_selected))
            .hover(|el| el.bg(theme.element_hover))
            .child(icon("undo", 12., theme.text_muted))
            .child(div().flex_1().child(t("Изменённые", "Changed")))
            .child(div().text_xs().child(changed.to_string()))
            .on_click(cx.listener(|this, _, window, cx| {
                this.search.focus_handle(cx).focus(window, cx);
                this.only_changed = !this.only_changed;
                this.open_dropdown = None;
                this.content_scroll.set_offset(Default::default());
                cx.notify();
            }));

        let mut nav = div()
            .id("settings-nav")
            .flex_1()
            .min_h_0()
            .pt_1()
            .border_t_1()
            .border_color(theme.border)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_0p5();
        for (ix, page) in pages.iter().enumerate() {
            let found = hits.map(|hits| hits[ix]);
            let selected = found.is_none() && ix == self.page;
            let expanded = selected && !self.folded;
            nav = nav.child(
                div()
                    .id(page.title)
                    .h(px(30.))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(if selected {
                        theme.text
                    } else {
                        theme.text_muted
                    })
                    .when(selected, |el| el.bg(theme.element_selected))
                    .when(found == Some(0), |el| el.opacity(0.45))
                    .hover(|el| el.bg(theme.element_hover))
                    .child(icon(
                        if expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        12.,
                        theme.text_muted,
                    ))
                    .child(div().flex_1().child(page.title))
                    .children(
                        found
                            .filter(|&n| n > 0)
                            .map(|n| div().text_xs().child(n.to_string())),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.search.focus_handle(cx).focus(window, cx);
                        // clicking the open page folds it, any other page opens
                        this.folded = selected && !this.folded;
                        this.go_to(ix, None, cx);
                    })),
            );
            if expanded {
                let current = self.current_section(page);
                for (section_ix, section) in page.sections.iter().enumerate() {
                    nav = nav.child(
                        div()
                            .id(ElementId::Name(format!("nav-{ix}-{section_ix}").into()))
                            .h(px(26.))
                            .pl(px(30.))
                            .pr_2()
                            .flex()
                            .items_center()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(if current == Some(section_ix) {
                                theme.text_accent
                            } else {
                                theme.text_muted
                            })
                            .hover(|el| el.bg(theme.element_hover).text_color(theme.text))
                            .child(section.title.clone())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.search.focus_handle(cx).focus(window, cx);
                                this.go_to(ix, Some(section_ix), cx)
                            })),
                    );
                }
            }
        }

        div()
            .w(px(250.))
            .flex_none()
            .h_full()
            .p_2()
            .flex()
            .flex_col()
            .bg(theme.panel_background)
            .border_r_1()
            .border_color(theme.border)
            .child(search)
            .child(changed)
            .child(nav)
            .child(
                div().pt_2().border_t_1().border_color(theme.border).child(
                    div()
                        .id("edit-file")
                        .h(px(30.))
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .rounded_md()
                        .cursor_pointer()
                        .text_color(theme.text_muted)
                        .hover(|el| el.bg(theme.element_hover).text_color(theme.text))
                        .child(icon("file", 12., theme.text_muted))
                        .child(t("Изменить в settings.toml", "Edit in settings.toml"))
                        .on_click(cx.listener(|this, _, _, cx| this.open_settings_file(cx))),
                ),
            )
    }

    /// The section being read, for the highlight in the list.
    fn current_section(&self, page: &Page) -> Option<usize> {
        if self.language.is_some() || page.sections.is_empty() {
            return None;
        }
        Some(self.section.unwrap_or_else(|| {
            self.content_scroll
                .top_item()
                .saturating_sub(page.first_section())
                .min(page.sections.len() - 1)
        }))
    }

    fn render_content(
        &self,
        pages: Vec<Page>,
        query: &str,
        changes: &Changes,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx).clone();
        let filtering = !query.is_empty() || self.only_changed;
        let mut children: Vec<AnyElement> = Vec::new();
        let language = self
            .language
            .clone()
            .filter(|_| !filtering && self.page == LANGUAGES_PAGE);
        if let Some(name) = language {
            let s = settings::get(cx).clone();
            children.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xl()
                    .child(
                        div()
                            .id("back-to-languages")
                            .text_color(theme.text_muted)
                            .cursor_pointer()
                            .hover(|el| el.text_color(theme.text))
                            .child(t("Языки", "Languages"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.language = None;
                                cx.notify();
                            })),
                    )
                    .child(div().text_color(theme.text_muted).child("›"))
                    .child(name.clone())
                    .into_any_element(),
            );
            for section in self.language_page(&name, &s, cx) {
                children.push(render_section(section.title, section.rows, changes, &theme));
            }
        } else if !filtering {
            let page = pages.into_iter().nth(self.page).expect("page index");
            children.push(div().text_xl().child(page.title).into_any_element());
            if let Some(hero) = page.hero {
                children.push(hero);
            }
            for section in page.sections {
                children.push(render_section(section.title, section.rows, changes, &theme));
            }
        } else {
            for (page_ix, page) in pages.into_iter().enumerate() {
                for (section_ix, section) in page.sections.into_iter().enumerate() {
                    let rows: Vec<Row> = section
                        .rows
                        .into_iter()
                        .filter(|row| {
                            self.is_shown(row, page.title, &section.title, query, changes)
                        })
                        .collect();
                    if rows.is_empty() {
                        continue;
                    }
                    let title = div()
                        .id(ElementId::Name(format!("go-{page_ix}-{section_ix}").into()))
                        .cursor_pointer()
                        .hover(|el| el.text_color(theme.text))
                        .child(format!("{} › {}", page.title, section.title))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.folded = false;
                            this.go_to(page_ix, Some(section_ix), cx)
                        }));
                    children.push(render_section(title, rows, changes, &theme));
                }
            }
            if children.is_empty() {
                children.push(
                    div()
                        .text_color(theme.text_muted)
                        .child(if query.is_empty() {
                            t("Всё по умолчанию", "Everything is at its default")
                        } else {
                            t("Ничего не найдено", "No matches")
                        })
                        .into_any_element(),
                );
            }
        }

        let children = children
            .into_iter()
            .map(|child| div().w_full().max_w(px(780.)).child(child));
        // the sections are its direct children, or it couldn't scroll to them
        let content = div()
            .id("settings-content")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.content_scroll)
            .on_scroll(cx.listener(|this, _, _, cx| {
                this.section = None;
                cx.notify();
            }))
            .px_10()
            .py_8()
            .children(children);
        crate::anim::page(
            content,
            // a new page (or a new search) settles in; typing doesn't replay it
            ElementId::Name(match (filtering, &self.language) {
                (true, _) => "content-search".into(),
                (false, Some(language)) => format!("content-{}-{language}", self.page).into(),
                (false, None) => format!("content-{}", self.page).into(),
            }),
        )
    }

    fn is_shown(
        &self,
        row: &Row,
        page: &str,
        section: &str,
        query: &str,
        changes: &Changes,
    ) -> bool {
        (!self.only_changed || row.is_changed(changes))
            && matches(&row.haystack(page, section), query)
    }
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let s = settings::get(cx).clone();
        let query = self.query(cx);
        let pages = self.pages(&s, cx);
        let changes = Changes::new(&s);
        let rows_where = |page: &Page, test: &dyn Fn(&Row, &str) -> bool| {
            page.sections
                .iter()
                .flat_map(|section| section.rows.iter().map(move |row| (row, &section.title)))
                .filter(|(row, section)| test(row, section))
                .count()
        };
        let changed = pages
            .iter()
            .map(|page| rows_where(page, &|row, _| row.is_changed(&changes)))
            .sum();
        let hits: Option<Vec<usize>> = (self.only_changed || !query.is_empty()).then(|| {
            pages
                .iter()
                .map(|page| {
                    rows_where(page, &|row, section| {
                        self.is_shown(row, page.title, section, &query, &changes)
                    })
                })
                .collect()
        });
        if let Some(section) = self.scroll_to_section.take() {
            self.content_scroll
                .scroll_to_top_of_item(pages[self.page].first_section() + section);
        }
        let nav = self.render_nav(&pages, hits.as_deref(), changed, cx);
        let content = self.render_content(pages, &query, &changes, cx);

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::back))
            .on_action(cx.listener(Self::focus_search))
            .on_action(
                cx.listener(|this, _: &NextPage, window, cx| this.step_page(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousPage, window, cx| this.step_page(false, window, cx)),
            )
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.ui_font_family.clone())
            .text_size(px(theme.ui_font_size))
            .child(self.render_title_bar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .child(nav)
                    .child(content),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_words_in_any_order_and_keys() {
        let row = Row::new("Size", div())
            .description("Text in the editor.")
            .key(&["editor", "font_size"]);
        let text = row.haystack("Editor", "Font");
        assert!(matches(&text, "size font"));
        assert!(matches(&text, "editor.font_size"));
        assert!(matches(&text, ""));
        assert!(!matches(&text, "font terminal"));
    }
}
