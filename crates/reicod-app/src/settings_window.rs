//! Settings window, laid out like Zed's: searchable page tree on the left,
//! sections of rows on the right. Every control writes straight to settings.toml.

use crate::i18n::t;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    anchored, deferred, div, prelude::*, px, size, uniform_list, AnyElement, App, Bounds,
    ClickEvent, Context, ElementId, Entity, FocusHandle, Focusable, Global, ScrollHandle,
    SharedString, Subscription, TitlebarOptions, UniformListScrollHandle, Window, WindowBounds,
    WindowControlArea, WindowHandle, WindowOptions,
};
use reicod_settings::{
    Autosave, CursorShape, KeyStatus, Provider, Settings, TerminalCursor, ThemeMode,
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

use controls::*;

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
                this.expanded[page] = true;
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

struct Section {
    title: SharedString,
    rows: Vec<Row>,
}

struct Row {
    title: SharedString,
    description: Option<SharedString>,
    control: AnyElement,
}

impl Row {
    fn new(title: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            title: title.into(),
            description: None,
            control: control.into_any_element(),
        }
    }

    fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    fn matches(&self, query: &str) -> bool {
        let contains = |s: &str| s.to_lowercase().contains(query);
        contains(&self.title) || self.description.as_deref().is_some_and(contains)
    }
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
    expanded: Vec<bool>,
    open_dropdown: Option<&'static str>,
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

        let mut subscriptions = vec![subscription];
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
            page: 0,
            language: None,
            expanded: {
                let mut expanded = vec![false; PAGE_COUNT];
                expanded[0] = true;
                expanded
            },
            open_dropdown: None,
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
    fn save_discord(&mut self, cx: &mut Context<Self>) {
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
        self.page = page;
        self.language = None;
        self.open_dropdown = None;
        self.search.update(cx, |input, cx| input.clear(cx));
        match section {
            // child 0 is the header, 1 the page title
            Some(section) => self.content_scroll.scroll_to_top_of_item(section + 2),
            None => self.content_scroll.set_offset(Default::default()),
        }
        cx.notify();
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
        searching: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx).clone();
        let icons = title_bar::icon_font(cx);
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
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.text_muted)
                    .when(!icons.is_empty(), |el| el.font_family(icons))
                    .child(if icons.is_empty() { "⌕" } else { "\u{E721}" }),
            )
            .child(self.search.clone());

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
            let selected = !searching && ix == self.page;
            let expanded = self.expanded[ix];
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
                    .hover(|el| el.bg(theme.element_hover))
                    .child(
                        div()
                            .w(px(12.))
                            .text_size(px(9.))
                            .when(!icons.is_empty(), |el| el.font_family(icons))
                            .child(chevron(expanded, !icons.is_empty())),
                    )
                    .child(page.title)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // clicking the open page folds it, any other page opens
                        let toggle = this.page == ix && this.query(cx).is_empty();
                        this.expanded[ix] = !toggle || !this.expanded[ix];
                        this.go_to(ix, None, cx);
                    })),
            );
            if expanded {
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
                            .text_color(theme.text_muted)
                            .hover(|el| el.bg(theme.element_hover).text_color(theme.text))
                            .child(section.title.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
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
            .child(nav)
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(kbd("Ctrl+,", &theme))
                    .child(t("открыть настройки", "open settings")),
            )
    }

    fn render_content(
        &self,
        pages: Vec<Page>,
        query: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx).clone();
        let header = div().flex().items_center().justify_end().pb_2().child(
            button(
                "edit-file",
                t("Изменить в settings.toml", "Edit in settings.toml"),
                &theme,
            )
            .on_click(cx.listener(|this, _, _, cx| this.open_settings_file(cx))),
        );

        let mut children = vec![header.into_any_element()];
        let language = self
            .language
            .clone()
            .filter(|_| query.is_empty() && self.page == LANGUAGES_PAGE);
        if let Some(name) = language {
            let s = settings::get(cx).clone();
            children.push(
                div()
                    .pt_4()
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
                children.push(render_section(section.title, section.rows, &theme));
            }
        } else if query.is_empty() {
            let page = pages.into_iter().nth(self.page).expect("page index");
            children.push(div().pt_4().text_xl().child(page.title).into_any_element());
            if let Some(hero) = page.hero {
                children.push(hero);
            }
            for section in page.sections {
                children.push(render_section(section.title, section.rows, &theme));
            }
        } else {
            for page in pages {
                for section in page.sections {
                    let section_matches = section.title.to_lowercase().contains(query);
                    let rows: Vec<Row> = section
                        .rows
                        .into_iter()
                        .filter(|row| section_matches || row.matches(query))
                        .collect();
                    if !rows.is_empty() {
                        let title = format!("{} › {}", page.title, section.title).into();
                        children.push(render_section(title, rows, &theme));
                    }
                }
            }
            if children.len() == 1 {
                children.push(
                    div()
                        .pt_8()
                        .text_color(theme.text_muted)
                        .child(t("Ничего не найдено", "No matches"))
                        .into_any_element(),
                );
            }
        }

        div()
            .id("settings-content")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.content_scroll)
            .px_10()
            .py_6()
            .child(crate::anim::page(
                div()
                    .w_full()
                    .max_w(px(780.))
                    .flex()
                    .flex_col()
                    .children(children),
                // a new page (or a new search) settles in; typing doesn't replay it
                ElementId::Name(match (query.is_empty(), &self.language) {
                    (false, _) => "content-search".into(),
                    (true, Some(language)) => format!("content-{}-{language}", self.page).into(),
                    (true, None) => format!("content-{}", self.page).into(),
                }),
            ))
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
        let nav = self.render_nav(&pages, !query.is_empty(), cx);
        let content = self.render_content(pages, &query, cx);

        div()
            .track_focus(&self.focus_handle)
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
