//! Settings window, laid out like Zed's: searchable page tree on the left,
//! sections of rows on the right. Every control writes straight to settings.toml.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    anchored, deferred, div, prelude::*, px, size, uniform_list, AnyElement, App, Bounds,
    ClickEvent, Context, ElementId, Entity, FocusHandle, Focusable, Global, ScrollHandle,
    SharedString, Subscription, TitlebarOptions, UniformListScrollHandle, Window, WindowBounds,
    WindowControlArea, WindowHandle, WindowOptions,
};
use reicod_settings::{
    KeyStatus, Provider, Settings, ThemeMode, FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, TAB_SIZE_RANGE,
};
use reicod_syntax::LanguageRegistry;
use reicod_ui::{theme, Theme};

use crate::settings;
use crate::text_input::{TextInput, TextInputEvent};
use crate::title_bar;
use crate::workspace::Workspace;

struct OpenSettingsWindow(WindowHandle<SettingsWindow>);

impl Global for OpenSettingsWindow {}

pub fn open(workspace: WindowHandle<Workspace>, cx: &mut App) {
    if let Some(OpenSettingsWindow(handle)) = cx.try_global::<OpenSettingsWindow>() {
        let handle = *handle;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }

    let bounds = Bounds::centered(None, size(px(1000.), px(720.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Настройки — ReiCod".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(size(px(700.), px(460.))),
        ..Default::default()
    };
    let window = cx.open_window(options, move |window, cx| {
        cx.new(|cx| SettingsWindow::new(workspace, window, cx))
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
}

impl FontTarget {
    fn path(self) -> [&'static str; 2] {
        match self {
            FontTarget::Ui => ["ui", "font_family"],
            FontTarget::Editor => ["editor", "font_family"],
        }
    }
}

pub struct SettingsWindow {
    focus_handle: FocusHandle,
    workspace: WindowHandle<Workspace>,
    search: Entity<TextInput>,
    page: usize,
    expanded: Vec<bool>,
    open_dropdown: Option<&'static str>,
    fonts: Vec<SharedString>,
    fonts_scroll: UniformListScrollHandle,
    content_scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl SettingsWindow {
    fn new(
        workspace: WindowHandle<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::new("Поиск настроек…", cx));
        let subscription = cx.subscribe(&search, |this, _, _: &TextInputEvent, cx| {
            this.open_dropdown = None;
            this.content_scroll.set_offset(Default::default());
            cx.notify();
        });
        search.focus_handle(cx).focus(window, cx);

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
            expanded: vec![true, false, false, false, false],
            open_dropdown: None,
            fonts,
            fonts_scroll: UniformListScrollHandle::new(),
            content_scroll: ScrollHandle::new(),
            _subscriptions: vec![subscription],
        }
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
            self.appearance_page(s, cx),
            self.editor_page(s, cx),
            self.languages_page(s, cx),
            self.extensions_page(cx),
            self.ai_page(s, cx),
        ]
    }

    fn appearance_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let current = match s.theme {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        };
        let themes = vec![
            ("dark".into(), "Тёмная".into()),
            ("light".into(), "Светлая".into()),
        ];
        Page {
            title: "Внешний вид",
            sections: vec![
                Section {
                    title: "Тема".into(),
                    rows: vec![Row::new(
                        "Тема",
                        self.dropdown("theme", current, themes, cx, |value, cx| {
                            settings::update(cx, |f| f.set(&["theme"], value.as_ref()))
                        }),
                    )
                    .description("Оформление интерфейса и редактора.")],
                },
                Section {
                    title: "Шрифт интерфейса".into(),
                    rows: vec![
                        Row::new(
                            "Шрифт",
                            self.font_dropdown(FontTarget::Ui, &s.ui.font_family, cx),
                        )
                        .description("Меню, панели и строка состояния."),
                        Row::new(
                            "Размер",
                            float_stepper(
                                "ui-size",
                                s.ui.font_size,
                                1.0,
                                FONT_SIZE_RANGE,
                                &["ui", "font_size"],
                                cx,
                            ),
                        ),
                    ],
                },
            ],
        }
    }

    fn editor_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        Page {
            title: "Редактор",
            sections: vec![
                Section {
                    title: "Шрифт".into(),
                    rows: vec![
                        Row::new(
                            "Шрифт",
                            self.font_dropdown(FontTarget::Editor, &s.editor.font_family, cx),
                        )
                        .description(
                            "Лучше моноширинный: Consolas, Cascadia Code, JetBrains Mono.",
                        ),
                        Row::new(
                            "Размер",
                            float_stepper(
                                "editor-size",
                                s.editor.font_size,
                                1.0,
                                FONT_SIZE_RANGE,
                                &["editor", "font_size"],
                                cx,
                            ),
                        ),
                        Row::new(
                            "Межстрочный интервал",
                            float_stepper(
                                "line-height",
                                s.editor.line_height,
                                0.1,
                                LINE_HEIGHT_RANGE,
                                &["editor", "line_height"],
                                cx,
                            ),
                        )
                        .description("Во сколько раз строка выше размера шрифта."),
                    ],
                },
                Section {
                    title: "Отступы".into(),
                    rows: vec![Row::new(
                        "Ширина табуляции",
                        int_stepper(
                            "tab-size".into(),
                            s.editor.tab_size,
                            &["editor", "tab_size"],
                            cx,
                        ),
                    )
                    .description(
                        "Сколько пробелов вставляет Tab. Можно задать отдельно для языка.",
                    )],
                },
            ],
        }
    }

    fn languages_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let mut languages: Vec<(String, Vec<String>, bool)> = LanguageRegistry::builtin()
            .languages()
            .map(|l| (l.name().to_owned(), l.config.path_suffixes.clone(), false))
            .collect();
        for language in crate::languages::registry(cx).languages() {
            if language.dir.is_some() {
                let suffixes = language.config.path_suffixes.clone();
                languages.push((language.name().to_owned(), suffixes, true));
            }
        }

        let sections = languages
            .into_iter()
            .map(|(name, builtin, user)| {
                let language = s.language(&name);
                let files = builtin
                    .iter()
                    .chain(&language.path_suffixes)
                    .map(|s| {
                        if s.contains('.') || s.starts_with(char::is_uppercase) {
                            s.clone()
                        } else {
                            format!(".{s}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("  ");
                let tab_note = if language.tab_size.is_none() {
                    "Как в редакторе."
                } else {
                    "Своя для этого языка."
                };
                let path = |key: &str| vec!["languages".to_owned(), name.clone(), key.to_owned()];
                Section {
                    title: if user {
                        format!("{name} · свой").into()
                    } else {
                        name.clone().into()
                    },
                    rows: vec![
                        Row::new(
                            "Подсветка",
                            toggle(
                                format!("enabled-{name}").into(),
                                language.enabled,
                                path("enabled"),
                                cx,
                            ),
                        )
                        .description("Если выключить, файлы открываются как обычный текст."),
                        Row::new("Файлы", div()).description(format!(
                            "{files}. Свои добавляются через path_suffixes в settings.toml."
                        )),
                        Row::new(
                            "Ширина табуляции",
                            int_stepper(
                                format!("tab-{name}").into(),
                                s.tab_size(Some(&name)),
                                &["languages", &name, "tab_size"],
                                cx,
                            ),
                        )
                        .description(tab_note),
                    ],
                }
            })
            .collect();
        Page {
            title: "Языки",
            sections,
        }
    }

    fn extensions_page(&self, cx: &mut Context<Self>) -> Page {
        let theme = theme(cx).clone();
        let mut folder = Vec::new();
        if let Some(dir) = reicod_settings::extensions_dir() {
            let shown = dir.display().to_string();
            folder.push(
                Row::new(
                    "Папка языков",
                    button("open-dir", "Открыть", &theme).on_click(move |_, _, cx| {
                        let _ = std::fs::create_dir_all(&dir);
                        cx.open_with_system(&dir);
                    }),
                )
                .description(format!(
                    "{shown}. Язык — папка с config.toml и highlights.scm."
                )),
            );
        }

        let mut installed: Vec<Row> = crate::languages::registry(cx)
            .languages()
            .filter(|l| l.dir.is_some())
            .map(|l| {
                Row::new(l.name().to_owned(), div()).description(format!(
                    "грамматика {}, файлы: {}",
                    l.config.grammar,
                    l.config.path_suffixes.join(", ")
                ))
            })
            .collect();
        if installed.is_empty() {
            installed.push(Row::new("Пока пусто", div()).description(
                "Пример config.toml: name = \"RON\", grammar = \"rust\", path_suffixes = [\"ron\"]. \
                 Загрузка новых грамматик в WASM появится позже.",
            ));
        }
        for error in settings::errors(cx) {
            installed.push(Row::new("Ошибка", div()).description(error.clone()));
        }

        Page {
            title: "Расширения",
            sections: vec![
                Section {
                    title: "Свои языки".into(),
                    rows: folder,
                },
                Section {
                    title: "Установленные".into(),
                    rows: installed,
                },
            ],
        }
    }

    fn ai_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let theme = theme(cx).clone();
        let muted = |text: String| div().text_color(theme.text_muted).child(text);
        let default =
            s.ai.default_agent
                .clone()
                .or_else(|| s.ai.agents.first().map(|a| a.name.clone()))
                .unwrap_or_default();

        let mut general = Vec::new();
        if !s.ai.agents.is_empty() {
            let names =
                s.ai.agents
                    .iter()
                    .map(|a| (a.name.clone().into(), a.name.clone().into()))
                    .collect();
            general.push(
                Row::new(
                    "Основной агент",
                    self.dropdown("default-agent", &default, names, cx, |value, cx| {
                        settings::update(cx, |f| f.set(&["ai", "default_agent"], value.as_ref()))
                    }),
                )
                .description("Будет отвечать в панели агента (появится в 0.7)."),
            );
        }
        let providers = Provider::ALL
            .iter()
            .map(|p| (p.key().into(), p.label().into()))
            .collect();
        general.push(
            Row::new(
                "Добавить агента",
                self.dropdown("add-agent", "", providers, cx, |value, cx| {
                    if let Some(provider) = Provider::ALL
                        .into_iter()
                        .find(|p| p.key() == value.as_ref())
                    {
                        settings::update(cx, |f| f.push_agent(&provider.template()));
                    }
                }),
            )
            .description(
                "Anthropic, OpenAI, совместимый сервер, Ollama или локальный агент по ACP.",
            ),
        );

        let mut sections = vec![Section {
            title: "Агенты".into(),
            rows: general,
        }];
        for (ix, agent) in s.ai.agents.iter().enumerate() {
            let mut rows = vec![Row::new("Провайдер", muted(agent.provider.label().into()))];
            if let Some(model) = &agent.model {
                rows.push(Row::new("Модель", muted(model.clone())));
            }
            if let Some(endpoint) = &agent.endpoint {
                rows.push(Row::new("Адрес", muted(endpoint.clone())));
            }
            if let Some(command) = &agent.command {
                let line = std::iter::once(command.clone())
                    .chain(agent.args.clone())
                    .collect::<Vec<_>>();
                rows.push(Row::new("Команда", muted(line.join(" "))));
            }
            let var = agent.api_key_env.clone().unwrap_or_default();
            match Settings::agent_key_status(agent) {
                KeyStatus::NotNeeded => {}
                KeyStatus::Found => rows.push(
                    Row::new("Ключ", div().text_color(theme.text_accent).child("найден"))
                        .description(format!("Из переменной окружения {var}.")),
                ),
                KeyStatus::Missing => rows.push(
                    Row::new("Ключ", div().text_color(theme.error).child("не задан")).description(
                        format!("Задай переменную окружения {var} и перезапусти ReiCod."),
                    ),
                ),
            }
            rows.push(
                Row::new(
                    "Удалить агента",
                    button(format!("remove-{ix}"), "Удалить", &theme)
                        .on_click(move |_, _, cx| settings::update(cx, |f| f.remove_agent(ix))),
                )
                .description("Модель, адрес и команду пока меняют в settings.toml."),
            );
            sections.push(Section {
                title: agent.name.clone().into(),
                rows,
            });
        }
        Page {
            title: "ИИ-агенты",
            sections,
        }
    }

    // --- controls ---

    fn dropdown(
        &self,
        id: &'static str,
        current: &str,
        options: Vec<(SharedString, SharedString)>,
        cx: &mut Context<Self>,
        on_select: impl Fn(SharedString, &mut App) + 'static,
    ) -> AnyElement {
        let theme = theme(cx).clone();
        let label = options
            .iter()
            .find(|(value, _)| value.as_ref() == current)
            .map(|(_, label)| label.clone())
            .unwrap_or_else(|| "Выбрать…".into());
        let on_select = Rc::new(on_select);

        let mut list = popover(id, &theme, cx);
        for (value, option) in options {
            let selected = value.as_ref() == current;
            let on_select = on_select.clone();
            list = list.child(
                option_row(
                    ElementId::Name(format!("{id}-{value}").into()),
                    option,
                    selected,
                    &theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_dropdown = None;
                    on_select(value.clone(), cx);
                    cx.notify();
                })),
            );
        }
        self.with_popover(id, dropdown_button(id, label, None, &theme), list, cx)
    }

    fn font_dropdown(
        &self,
        target: FontTarget,
        current: &Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = theme(cx).clone();
        let id = match target {
            FontTarget::Ui => "ui-font",
            FontTarget::Editor => "editor-font",
        };
        let label: SharedString = match current {
            Some(family) => family.clone().into(),
            None => {
                let default = match target {
                    FontTarget::Ui => Theme::dark().ui_font_family,
                    FontTarget::Editor => Theme::dark().buffer_font_family,
                };
                format!("{default} (по умолчанию)").into()
            }
        };
        let preview = current.clone().map(SharedString::from);
        let current = current.clone();

        let list = popover(id, &theme, cx).w(px(280.)).h(px(320.)).child(
            uniform_list(
                "fonts",
                self.fonts.len() + 1,
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    let theme = reicod_ui::theme(cx).clone();
                    range
                        .map(|ix| {
                            // row 0 resets to the default font
                            let family = ix.checked_sub(1).map(|i| this.fonts[i].clone());
                            let selected = family.as_deref() == current.as_deref();
                            let label = family.clone().unwrap_or_else(|| "По умолчанию".into());
                            option_row(ix.into(), label, selected, &theme).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.open_dropdown = None;
                                    let path = target.path();
                                    match &family {
                                        Some(f) => {
                                            settings::update(cx, |file| file.set(&path, f.as_ref()))
                                        }
                                        None => settings::update(cx, |file| file.remove(&path)),
                                    }
                                },
                            ))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .track_scroll(&self.fonts_scroll),
        );
        self.with_popover(id, dropdown_button(id, label, preview, &theme), list, cx)
    }

    fn with_popover(
        &self,
        id: &'static str,
        button: gpui::Stateful<gpui::Div>,
        list: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.open_dropdown == Some(id);
        div()
            .flex()
            .flex_col()
            .items_end()
            .child(button.on_click(cx.listener(move |this, _, _, cx| {
                this.open_dropdown = if this.open_dropdown == Some(id) {
                    None
                } else {
                    Some(id)
                };
                cx.notify();
            })))
            .when(open, |el| {
                el.child(
                    deferred(anchored().snap_to_window_with_margin(px(8.)).child(list))
                        .with_priority(1),
                )
            })
            .into_any_element()
    }

    // --- layout ---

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
                    .child("Настройки"),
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
                    .child("открыть настройки"),
            )
    }

    fn render_content(
        &self,
        pages: Vec<Page>,
        query: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx).clone();
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .pb_2()
            .child(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .bg(theme.element_selected)
                    .text_color(theme.text_accent)
                    .child("Пользователь"),
            )
            .child(
                button("edit-file", "Изменить в settings.toml", &theme)
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings_file(cx))),
            );

        let mut children = vec![header.into_any_element()];
        if query.is_empty() {
            let page = pages.into_iter().nth(self.page).expect("page index");
            children.push(div().pt_4().text_xl().child(page.title).into_any_element());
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
                        .child("Ничего не найдено")
                        .into_any_element(),
                );
            }
        }

        div()
            .id("settings-content")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.content_scroll)
            .px_10()
            .py_6()
            .child(div().max_w(px(780.)).flex().flex_col().children(children))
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
            .child(div().flex_1().min_h_0().flex().child(nav).child(content))
    }
}

fn render_section(title: SharedString, rows: Vec<Row>, theme: &Theme) -> AnyElement {
    let header = div()
        .pb_2()
        .border_b_1()
        .border_color(theme.border)
        .font_family(theme.buffer_font_family.clone())
        .text_sm()
        .text_color(theme.text_muted)
        .child(title);
    let mut section = div().pt_6().flex().flex_col().child(header);
    for row in rows {
        let text = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w_0()
            .child(row.title)
            .when_some(row.description, |el, d| {
                el.child(div().text_sm().text_color(theme.text_muted).child(d))
            });
        section = section.child(
            div()
                .min_h(px(60.))
                .py_3()
                .flex()
                .items_center()
                .justify_between()
                .gap_8()
                .border_b_1()
                .border_color(theme.border)
                .child(text)
                .child(div().flex_none().child(row.control)),
        );
    }
    section.into_any_element()
}

fn chevron(expanded: bool, icon_font: bool) -> &'static str {
    match (icon_font, expanded) {
        (true, true) => "\u{E70D}",
        (true, false) => "\u{E76C}",
        (false, true) => "⌄",
        (false, false) => "›",
    }
}

fn kbd(keys: &'static str, theme: &Theme) -> impl IntoElement {
    div()
        .px_1()
        .rounded_sm()
        .bg(theme.element_selected)
        .font_family(theme.buffer_font_family.clone())
        .child(keys)
}

fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(ElementId::Name(id.into()))
        .h(px(30.))
        .px_3()
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .bg(theme.panel_background)
        .cursor_pointer()
        .hover(|el| el.bg(theme.element_hover))
        .child(label.into())
}

fn dropdown_button(
    id: &'static str,
    label: SharedString,
    font: Option<SharedString>,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let mut text = div().child(label);
    if let Some(font) = font {
        text = text.font_family(font);
    }
    button(id, "", theme)
        .gap_3()
        .child(text)
        .child(div().text_xs().text_color(theme.text_muted).child("⌃⌄"))
}

fn popover(
    id: &'static str,
    theme: &Theme,
    cx: &mut Context<SettingsWindow>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(ElementId::Name(format!("{id}-popover").into()))
        .occlude()
        .min_w(px(200.))
        .py_1()
        .flex()
        .flex_col()
        .bg(theme.panel_background)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .shadow_lg()
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.open_dropdown = None;
            cx.notify();
        }))
}

fn option_row(
    id: ElementId,
    label: SharedString,
    selected: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(28.))
        .mx_1()
        .px_3()
        .flex()
        .items_center()
        .rounded_sm()
        .cursor_pointer()
        .text_color(if selected {
            theme.text_accent
        } else {
            theme.text
        })
        .hover(|el| el.bg(theme.element_hover))
        .child(label)
}

fn float_stepper(
    id: &'static str,
    value: f32,
    step: f32,
    (min, max): (f32, f32),
    path: &'static [&'static str],
    cx: &App,
) -> impl IntoElement {
    let set = move |delta: f32| {
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let next = (((value + delta) * 10.).round() / 10.).clamp(min, max);
            settings::update(cx, |f| f.set(path, next as f64));
        }
    };
    let shown = if step < 1. {
        format!("{value:.1}")
    } else {
        format!("{value}")
    };
    let (dec, inc) = stepper_buttons(id, theme(cx));
    stepper_frame(theme(cx))
        .child(dec.on_click(set(-step)))
        .child(div().w(px(40.)).flex().justify_center().child(shown))
        .child(inc.on_click(set(step)))
}

fn int_stepper(id: SharedString, value: usize, path: &[&str], cx: &App) -> impl IntoElement {
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    let (min, max) = TAB_SIZE_RANGE;
    let set = move |next: usize| {
        let path = path.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            settings::update(cx, |f| f.set(&keys, next.clamp(min, max) as i64));
        }
    };
    let (dec, inc) = stepper_buttons(&id, theme(cx));
    stepper_frame(theme(cx))
        .child(dec.on_click(set(value.saturating_sub(1))))
        .child(
            div()
                .w(px(40.))
                .flex()
                .justify_center()
                .child(value.to_string()),
        )
        .child(inc.on_click(set(value + 1)))
}

fn stepper_frame(theme: &Theme) -> gpui::Div {
    div()
        .h(px(30.))
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .bg(theme.panel_background)
}

fn stepper_buttons(
    id: &str,
    theme: &Theme,
) -> (gpui::Stateful<gpui::Div>, gpui::Stateful<gpui::Div>) {
    let half = |suffix: &str, glyph: &'static str| {
        div()
            .id(ElementId::Name(format!("{id}-{suffix}").into()))
            .w(px(30.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(theme.text_muted)
            .hover(|el| el.bg(theme.element_hover).text_color(theme.text))
            .child(glyph)
    };
    (half("dec", "−"), half("inc", "+"))
}

fn toggle(id: SharedString, on: bool, path: Vec<String>, cx: &App) -> impl IntoElement {
    let theme = theme(cx);
    div()
        .id(ElementId::Name(id))
        .w(px(40.))
        .h(px(22.))
        .p(px(3.))
        .flex()
        .when(on, |el| el.justify_end())
        .rounded_full()
        .cursor_pointer()
        .border_1()
        .border_color(theme.border)
        .bg(if on {
            theme.text_accent.opacity(0.55)
        } else {
            theme.element_selected
        })
        .child(div().size(px(14.)).rounded_full().bg(if on {
            gpui::white()
        } else {
            theme.text_muted
        }))
        .on_click(move |_, _, cx| {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            settings::update(cx, |f| f.set(&keys, !on));
        })
}
