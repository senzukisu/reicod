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
    KeyStatus, Provider, Settings, ThemeMode, FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, TAB_SIZE_RANGE,
};
use reicod_syntax::LanguageRegistry;
use reicod_ui::{theme, Theme};

use crate::settings;
use crate::text_input::{TextInput, TextInputEvent};
use crate::title_bar;
use crate::workspace::Workspace;
use crate::VERSION;

struct OpenSettingsWindow(WindowHandle<SettingsWindow>);

impl Global for OpenSettingsWindow {}

pub const KEYMAP_PAGE: usize = 4;
pub const EXTENSIONS_PAGE: usize = 5;
/// Index of the About page.
pub const ABOUT_PAGE: usize = 7;
const PAGE_COUNT: usize = 8;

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
        let search = cx.new(|cx| TextInput::new(t("Поиск настроек…", "Search settings…"), cx));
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
            expanded: {
                let mut expanded = vec![false; PAGE_COUNT];
                expanded[0] = true;
                expanded
            },
            open_dropdown: None,
            fonts,
            fonts_scroll: UniformListScrollHandle::new(),
            content_scroll: ScrollHandle::new(),
            _subscriptions: vec![
                subscription,
                cx.observe(&crate::updater::updater(cx), |_, _, cx| cx.notify()),
            ],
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
            self.terminal_page(s, cx),
            self.keymap_page(s, cx),
            self.extensions_page(cx),
            self.ai_page(s, cx),
            self.about_page(cx),
        ]
    }

    fn appearance_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let current = match s.theme {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        };
        let themes = vec![
            ("dark".into(), t("Тёмная", "Dark").into()),
            ("light".into(), t("Светлая", "Light").into()),
        ];
        let language = s.ui.language.clone().unwrap_or_default();
        let languages = vec![
            ("".into(), t("Как в системе", "System").into()),
            ("ru".into(), "Русский".into()),
            ("en".into(), "English".into()),
        ];
        Page {
            hero: None,
            title: t("Внешний вид", "Appearance"),
            sections: vec![
                Section {
                    title: t("Тема", "Theme").into(),
                    rows: vec![Row::new(
                        t("Тема", "Theme"),
                        self.dropdown("theme", current, themes, cx, |value, cx| {
                            settings::update(cx, |f| f.set(&["theme"], value.as_ref()))
                        }),
                    )
                    .description(t(
                        "Оформление интерфейса и редактора.",
                        "Colors of the interface and the editor.",
                    ))],
                },
                Section {
                    title: t("Язык", "Language").into(),
                    rows: vec![Row::new(
                        t("Язык интерфейса", "Interface language"),
                        self.dropdown("ui-language", &language, languages, cx, |value, cx| {
                            settings::update(cx, |f| {
                                if value.is_empty() {
                                    f.remove(&["ui", "language"]);
                                } else {
                                    f.set(&["ui", "language"], value.as_ref());
                                }
                            })
                        }),
                    )
                    .description(t(
                        "Меню, окна и сообщения. Документация есть на обоих языках.",
                        "Menus, windows and messages. The docs come in both languages.",
                    ))],
                },
                Section {
                    title: t("Шрифт интерфейса", "Interface font").into(),
                    rows: vec![
                        Row::new(
                            t("Шрифт", "Font"),
                            self.font_dropdown(FontTarget::Ui, &s.ui.font_family, cx),
                        )
                        .description(t(
                            "Меню, панели и строка состояния.",
                            "Menus, panels and the status bar.",
                        )),
                        Row::new(
                            t("Размер", "Size"),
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
            hero: None,
            title: t("Редактор", "Editor"),
            sections: vec![
                Section {
                    title: t("Шрифт", "Font").into(),
                    rows: vec![
                        Row::new(
                            t("Шрифт", "Font"),
                            self.font_dropdown(FontTarget::Editor, &s.editor.font_family, cx),
                        )
                        .description(
                            t(
                                "Лучше моноширинный. По умолчанию встроенный JetBrains Mono.",
                                "A monospaced font works best. JetBrains Mono is built in and used by default.",
                            ),
                        ),
                        Row::new(
                            t("Размер", "Size"),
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
                            t("Межстрочный интервал", "Line height"),
                            float_stepper(
                                "line-height",
                                s.editor.line_height,
                                0.1,
                                LINE_HEIGHT_RANGE,
                                &["editor", "line_height"],
                                cx,
                            ),
                        )
                        .description(t("Во сколько раз строка выше размера шрифта.", "Line height as a multiple of the font size.")),
                    ],
                },
                Section {
                    title: t("Отступы", "Indentation").into(),
                    rows: vec![Row::new(
                        t("Ширина табуляции", "Tab size"),
                        int_stepper(
                            "tab-size".into(),
                            s.editor.tab_size,
                            &["editor", "tab_size"],
                            cx,
                        ),
                    )
                    .description(
                        t(
                            "Сколько пробелов вставляет Tab. Можно задать отдельно для языка.",
                            "How many spaces Tab inserts. Can be set per language.",
                        ),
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
                    t("Как в редакторе.", "Same as the editor.")
                } else {
                    t("Своя для этого языка.", "Set for this language.")
                };
                let path = |key: &str| vec!["languages".to_owned(), name.clone(), key.to_owned()];
                Section {
                    title: if user {
                        crate::tr!("{name} · свой", "{name} · custom").into()
                    } else {
                        name.clone().into()
                    },
                    rows: vec![
                        Row::new(
                            t("Подсветка", "Highlighting"),
                            toggle(
                                format!("enabled-{name}").into(),
                                language.enabled,
                                path("enabled"),
                                cx,
                            ),
                        )
                        .description(crate::tr!("Файлы: {files}", "Files: {files}")),
                        Row::new(
                            t("Ширина табуляции", "Tab size"),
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
            hero: None,
            title: t("Языки", "Languages"),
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
                    t("Папка языков", "Languages folder"),
                    button("open-dir", t("Открыть", "Open"), &theme).on_click(move |_, _, cx| {
                        let _ = std::fs::create_dir_all(&dir);
                        cx.open_with_system(&dir);
                    }),
                )
                .description(crate::tr!(
                    "{shown}. Язык — папка с config.toml и highlights.scm.",
                    "{shown}. A language is a folder with config.toml and highlights.scm."
                )),
            );
        }

        let mut installed: Vec<Row> = crate::languages::registry(cx)
            .languages()
            .filter(|l| l.dir.is_some())
            .map(|l| {
                let grammar = &l.config.grammar;
                let files = l.config.path_suffixes.join(", ");
                Row::new(l.name().to_owned(), div()).description(crate::tr!(
                    "грамматика {grammar}, файлы: {files}",
                    "grammar {grammar}, files: {files}"
                ))
            })
            .collect();
        if installed.is_empty() {
            installed.push(Row::new(t("Пока пусто", "Nothing yet"), div()).description(t(
                "Пример config.toml: name = \"RON\", grammar = \"rust\", path_suffixes = [\"ron\"]. \
                 Загрузка новых грамматик и тем появится в 0.6–0.8.",
                "Example config.toml: name = \"RON\", grammar = \"rust\", path_suffixes = [\"ron\"]. \
                 Installing new grammars and themes comes in 0.6–0.8.",
            )));
        }
        for error in settings::errors(cx) {
            installed.push(Row::new(t("Ошибка", "Error"), div()).description(error.clone()));
        }

        Page {
            hero: None,
            title: t("Расширения", "Extensions"),
            sections: vec![
                Section {
                    title: t("Свои языки", "Custom languages").into(),
                    rows: folder,
                },
                Section {
                    title: t("Установленные", "Installed").into(),
                    rows: installed,
                },
                Section {
                    title: t("Скоро", "Coming soon").into(),
                    rows: vec![
                        Row::new(t("Свои темы", "Custom themes"), div()).description(t(
                            "Цвета интерфейса и подсветки в файле .toml, с горячей перезагрузкой. Версия 0.6.",
                            "Interface and syntax colors in a .toml file, reloaded live. Version 0.6.",
                        )),
                        Row::new(t("Каталог расширений", "Extension gallery"), div()).description(t(
                            "Языки, темы и команды в WASM, установка из окна настроек. Версия 0.8.",
                            "Languages, themes and commands in WASM, installed from this window. Version 0.8.",
                        )),
                    ],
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
                    t("Основной агент", "Default agent"),
                    self.dropdown("default-agent", &default, names, cx, |value, cx| {
                        settings::update(cx, |f| f.set(&["ai", "default_agent"], value.as_ref()))
                    }),
                )
                .description(t(
                    "Будет отвечать в панели агента (появится в 0.7).",
                    "Answers in the agent panel (coming in 0.7).",
                )),
            );
        }
        let providers = Provider::ALL
            .iter()
            .map(|p| (p.key().into(), p.label().into()))
            .collect();
        general.push(
            Row::new(
                t("Добавить агента", "Add agent"),
                self.dropdown("add-agent", "", providers, cx, |value, cx| {
                    if let Some(provider) = Provider::ALL
                        .into_iter()
                        .find(|p| p.key() == value.as_ref())
                    {
                        settings::update(cx, |f| f.push_agent(&provider.template()));
                    }
                }),
            )
            .description(t(
                "Anthropic, OpenAI, совместимый сервер, Ollama или локальный агент по ACP.",
                "Anthropic, OpenAI, a compatible server, Ollama or a local ACP agent.",
            )),
        );

        let mut sections = vec![Section {
            title: t("Агенты", "Agents").into(),
            rows: general,
        }];
        for (ix, agent) in s.ai.agents.iter().enumerate() {
            let mut rows = vec![Row::new(
                t("Провайдер", "Provider"),
                muted(agent.provider.label().into()),
            )];
            if let Some(model) = &agent.model {
                rows.push(Row::new(t("Модель", "Model"), muted(model.clone())));
            }
            if let Some(endpoint) = &agent.endpoint {
                rows.push(Row::new(t("Адрес", "Endpoint"), muted(endpoint.clone())));
            }
            if let Some(command) = &agent.command {
                let line = std::iter::once(command.clone())
                    .chain(agent.args.clone())
                    .collect::<Vec<_>>();
                rows.push(Row::new(t("Команда", "Command"), muted(line.join(" "))));
            }
            let var = agent.api_key_env.clone().unwrap_or_default();
            match Settings::agent_key_status(agent) {
                KeyStatus::NotNeeded => {}
                KeyStatus::Found => rows.push(
                    Row::new(
                        t("Ключ", "Key"),
                        div()
                            .text_color(theme.text_accent)
                            .child(t("найден", "found")),
                    )
                    .description(crate::tr!(
                        "Из переменной окружения {var}.",
                        "From the {var} environment variable."
                    )),
                ),
                KeyStatus::Missing => rows.push(
                    Row::new(
                        t("Ключ", "Key"),
                        div()
                            .text_color(theme.error)
                            .child(t("не задан", "not set")),
                    )
                    .description(crate::tr!(
                        "Задай переменную окружения {var} и перезапусти ReiCod.",
                        "Set the {var} environment variable and restart ReiCod."
                    )),
                ),
            }
            rows.push(
                Row::new(
                    t("Удалить агента", "Remove agent"),
                    button(format!("remove-{ix}"), t("Удалить", "Remove"), &theme)
                        .on_click(move |_, _, cx| settings::update(cx, |f| f.remove_agent(ix))),
                )
                .description(t(
                    "Модель, адрес и команду пока меняют в settings.toml.",
                    "Model, endpoint and command are edited in settings.toml for now.",
                )),
            );
            sections.push(Section {
                title: agent.name.clone().into(),
                rows,
            });
        }
        Page {
            hero: None,
            title: t("ИИ-агенты", "AI agents"),
            sections,
        }
    }

    fn terminal_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let (default_program, _) = reicod_terminal::default_shell();
        let mut shells: Vec<(SharedString, SharedString)> = vec![(
            "".into(),
            crate::tr!(
                "По умолчанию ({default_program})",
                "Default ({default_program})"
            )
            .into(),
        )];
        for (program, label) in available_shells() {
            shells.push((program.into(), label.into()));
        }
        let current = s.terminal.shell.clone().unwrap_or_default();
        Page {
            hero: None,
            title: t("Терминал", "Terminal"),
            sections: vec![
                Section {
                    title: t("Оболочка", "Shell").into(),
                    rows: vec![Row::new(
                        t("Программа", "Program"),
                        self.dropdown("terminal-shell", &current, shells, cx, |value, cx| {
                            settings::update(cx, |f| {
                                if value.is_empty() {
                                    f.remove(&["terminal", "shell"]);
                                    f.remove(&["terminal", "args"]);
                                    return;
                                }
                                f.set(&["terminal", "shell"], value.as_ref());
                                let args: &[&str] = match value.as_ref() {
                                    "powershell.exe" | "pwsh.exe" => &["-NoLogo"],
                                    v if v.ends_with("bash.exe") => &["--login", "-i"],
                                    _ => &[],
                                };
                                if args.is_empty() {
                                    f.remove(&["terminal", "args"]);
                                } else {
                                    f.set(
                                        &["terminal", "args"],
                                        args.iter().copied().collect::<toml_edit::Array>(),
                                    );
                                }
                            })
                        }),
                    )
                    .description(t(
                        "Новые терминалы (Ctrl+`) запускают эту программу в папке проекта.",
                        "New terminals (Ctrl+`) run this program in the project folder.",
                    ))],
                },
                Section {
                    title: t("Шрифт", "Font").into(),
                    rows: vec![
                        Row::new(
                            t("Шрифт", "Font"),
                            self.font_dropdown(FontTarget::Terminal, &s.terminal.font_family, cx),
                        )
                        .description(t(
                            "По умолчанию как в редакторе.",
                            "Same as the editor by default.",
                        )),
                        Row::new(
                            t("Размер", "Size"),
                            float_stepper(
                                "terminal-size",
                                s.terminal.font_size.unwrap_or(s.editor.font_size),
                                1.0,
                                FONT_SIZE_RANGE,
                                &["terminal", "font_size"],
                                cx,
                            ),
                        ),
                    ],
                },
            ],
        }
    }

    fn keymap_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        use crate::editor_view as editor;
        use crate::keymap::Preset;

        let theme = theme(cx).clone();
        let preset = Preset::from_setting(s.ui.keymap.as_deref());
        let presets = Preset::ALL
            .iter()
            .map(|p| (p.id().into(), p.name().into()))
            .collect();
        let preset_row = Row::new(
            t("Как в редакторе", "Base keymap"),
            self.dropdown("keymap-preset", preset.id(), presets, cx, |value, cx| {
                settings::update(cx, |f| f.set(&["ui", "keymap"], value.as_ref()))
            }),
        )
        .description(t(
            "Привычные сочетания из VS Code, JetBrains или Sublime Text. Меняются сразу.",
            "Familiar shortcuts from VS Code, JetBrains or Sublime Text. Applied right away.",
        ));

        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let keys_for = |action: &dyn gpui::Action| {
            keymap
                .bindings_for_action(action)
                .last()
                .map(crate::keymap::binding_label)
                .unwrap_or_else(|| "—".into())
        };
        let rows = crate::workspace::commands()
            .into_iter()
            .map(|(name, action)| Row::new(name, kbd_owned(keys_for(action.as_ref()), &theme)))
            .collect();
        let editing: Vec<(&'static str, Box<dyn gpui::Action>)> = vec![
            (t("Найти", "Find"), Box::new(editor::Find)),
            (t("Заменить", "Replace"), Box::new(editor::FindAndReplace)),
            (
                t("Удалить строку", "Delete line"),
                Box::new(editor::DeleteLine),
            ),
            (
                t("Дублировать строку", "Duplicate line"),
                Box::new(editor::DuplicateLine),
            ),
            (
                t("Строку вверх", "Move line up"),
                Box::new(editor::MoveLineUp),
            ),
            (
                t("Строку вниз", "Move line down"),
                Box::new(editor::MoveLineDown),
            ),
            (t("Отменить", "Undo"), Box::new(editor::Undo)),
            (t("Повторить", "Redo"), Box::new(editor::Redo)),
        ];
        let editing = editing
            .into_iter()
            .map(|(name, action)| Row::new(name, kbd_owned(keys_for(action.as_ref()), &theme)))
            .collect();
        Page {
            hero: None,
            title: t("Горячие клавиши", "Keyboard shortcuts"),
            sections: vec![
                Section {
                    title: t("Пресет", "Preset").into(),
                    rows: vec![preset_row],
                },
                Section {
                    title: t("Команды", "Commands").into(),
                    rows,
                },
                Section {
                    title: t("Редактирование", "Editing").into(),
                    rows: editing,
                },
                Section {
                    title: t("Свои клавиши", "Custom keys").into(),
                    rows: vec![Row::new(
                        t("Полный список", "Full list"),
                        button("keymap-docs", t("Открыть", "Open"), &theme).on_click(|_, _, cx| {
                            let docs = if crate::i18n::is_ru() { "docs/ru/keymap.md" } else { "docs/keymap.md" };
                            cx.open_url(&format!("{}/blob/main/{docs}", crate::workspace::REPO_URL));
                        }),
                    )
                    .description(t(
                        "Все команды есть в палитре (Ctrl+Shift+P). Переназначать клавиши можно будет в keymap.toml.",
                        "Every command is in the palette (Ctrl+Shift+P). Remapping keys via keymap.toml is coming.",
                    ))],
                },
            ],
        }
    }

    /// Check → download with a progress bar → restart.
    fn update_row(&self, cx: &mut Context<Self>) -> Row {
        use crate::updater::State;
        let theme = theme(cx).clone();
        let updater = crate::updater::updater(cx);
        let action = |id: &'static str,
                      label: &'static str,
                      f: fn(
            &mut crate::updater::Updater,
            &mut Context<crate::updater::Updater>,
        )| {
            button(id, label, &theme).on_click(move |_, _, cx| {
                let updater = crate::updater::updater(cx);
                updater.update(cx, f);
            })
        };
        let (control, description): (AnyElement, SharedString) = match &updater.read(cx).state {
            State::Idle => (
                action("update-check", t("Проверить", "Check"), |u, cx| {
                    u.check_now(cx)
                })
                .into_any_element(),
                crate::tr!("Установлена версия {}.", "You have version {}.", VERSION).into(),
            ),
            State::Checking => (
                div()
                    .text_color(theme.text_muted)
                    .child(t("Проверяем…", "Checking…"))
                    .into_any_element(),
                crate::tr!("Установлена версия {}.", "You have version {}.", VERSION).into(),
            ),
            State::UpToDate => (
                action("update-check", t("Проверить", "Check"), |u, cx| {
                    u.check_now(cx)
                })
                .into_any_element(),
                crate::tr!(
                    "{} — последняя версия.",
                    "{} is the latest version.",
                    VERSION
                )
                .into(),
            ),
            State::Available(release) => (
                action(
                    "update-download",
                    t("Скачать и установить", "Download and install"),
                    |u, cx| u.download(cx),
                )
                .into_any_element(),
                crate::tr!(
                    "Вышла версия {}, у вас {}.",
                    "Version {} is out, you have {}.",
                    release.version(),
                    VERSION
                )
                .into(),
            ),
            State::Downloading {
                release,
                received,
                total,
            } => {
                let fraction = updater.read(cx).fraction().unwrap_or(0.0);
                let mb = |b: u64| b as f64 / 1_048_576.0;
                let size = match total {
                    Some(total) => format!("{:.1} / {:.1} MB", mb(*received), mb(*total)),
                    None => format!("{:.1} MB", mb(*received)),
                };
                (
                    div()
                        .w(px(220.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .h(px(6.))
                                .w_full()
                                .rounded_full()
                                .bg(theme.element_selected)
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(fraction.max(0.02)))
                                        .rounded_full()
                                        .bg(theme.text_accent),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(format!("{}%", (fraction * 100.0) as u32))
                                .child(size),
                        )
                        .into_any_element(),
                    crate::tr!("Загружаем {}…", "Downloading {}…", release.version()).into(),
                )
            }
            State::Ready { release, .. } => (
                action(
                    "update-restart",
                    t("Перезапустить", "Restart"),
                    |u, cx| u.restart(cx),
                )
                .into_any_element(),
                crate::tr!(
                    "Версия {} загружена. ReiCod перезапустится уже обновлённым.",
                    "Version {} is ready. ReiCod will restart updated.",
                    release.version()
                )
                .into(),
            ),
            State::Failed(err) => (
                action("update-check", t("Ещё раз", "Try again"), |u, cx| {
                    u.check_now(cx)
                })
                .into_any_element(),
                crate::tr!("Не получилось: {}", "Didn't work: {}", err).into(),
            ),
        };
        Row::new(t("Обновления", "Updates"), control).description(description)
    }

    fn about_page(&self, cx: &mut Context<Self>) -> Page {
        let theme = theme(cx).clone();
        let repo = crate::workspace::REPO_URL;
        let link = |id: &'static str, label: &'static str, url: String| {
            button(id, label, &theme).on_click(move |_, _, cx| cx.open_url(&url))
        };
        let open_dir = |id: &'static str, dir: Option<std::path::PathBuf>| {
            button(id, t("Открыть", "Open"), &theme).on_click(move |_, _, cx| {
                if let Some(dir) = &dir {
                    let _ = std::fs::create_dir_all(dir);
                    cx.open_with_system(dir);
                }
            })
        };

        let icon = gpui::img(std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../../../assets/icon.png").to_vec(),
        )))
        .size(px(88.));
        let hero = div()
            .mt_6()
            .p_6()
            .flex()
            .items_center()
            .gap_6()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.panel_background)
            .child(icon)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_2xl().child("ReiCod"))
                    .child(
                        div()
                            .text_color(theme.text_muted)
                            .child(crate::tr!(
                                "Версия {VERSION}",
                                "Version {VERSION}"
                            )),
                    )
                    .child(div().text_sm().text_color(theme.text_muted).child(t(
                        "Быстрый редактор кода и заметок на Rust. Код и заметки о нём — в одном окне.",
                        "A fast code and notes editor in Rust. Your code and the notes about it, in one window.",
                    )))
                    .child(
                        div()
                            .pt_3()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(link("about-github", "GitHub", repo.to_owned()))
                            .child(link(
                                "about-changes",
                                t("Что нового", "What's new"),
                                format!("{repo}/blob/main/{}", crate::workspace::changelog_path()),
                            ))
                            .child(link(
                                "about-issue",
                                t("Сообщить об ошибке", "Report a bug"),
                                format!("{repo}/issues/new"),
                            )),
                    ),
            );

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()));
        let data_dir = reicod_settings::config_dir();
        let shown = |dir: &Option<std::path::PathBuf>| {
            dir.as_ref()
                .map(|d| d.display().to_string())
                .unwrap_or_default()
        };

        let credit = |name: &'static str, what: &'static str, url: &'static str| {
            Row::new(name, link(name, t("Сайт", "Website"), url.to_owned())).description(what)
        };

        Page {
            hero: Some(hero.into_any_element()),
            title: t("О ReiCod", "About ReiCod"),
            sections: vec![
                Section {
                    title: t("Программа", "Application").into(),
                    rows: vec![
                        self.update_row(cx),
                        Row::new(
                            t("Лицензия", "License"),
                            div().text_color(theme.text_muted).child("MIT"),
                        )
                        .description(t(
                            "Код открыт, его можно читать, менять и распространять.",
                            "Open source: read it, change it, share it.",
                        )),
                    ],
                },
                Section {
                    title: t("Папки", "Folders").into(),
                    rows: vec![
                        Row::new(
                            t("Программа", "Program"),
                            open_dir("about-exe", exe_dir.clone()),
                        )
                        .description(shown(&exe_dir)),
                        Row::new(
                            t("Настройки и данные", "Settings and data"),
                            open_dir("about-data", data_dir.clone()),
                        )
                        .description(shown(&data_dir)),
                    ],
                },
                Section {
                    title: t("Сделано на", "Built with").into(),
                    rows: vec![
                        credit(
                            "GPUI",
                            t(
                                "Интерфейс на видеокарте, из Zed",
                                "GPU-accelerated UI framework from Zed",
                            ),
                            "https://gpui.rs",
                        ),
                        credit(
                            "tree-sitter",
                            t("Разбор и подсветка кода", "Parsing and highlighting"),
                            "https://tree-sitter.github.io",
                        ),
                        credit(
                            "alacritty_terminal",
                            t("Эмуляция терминала", "Terminal emulation"),
                            "https://github.com/alacritty/alacritty",
                        ),
                        credit(
                            "ropey",
                            t("Хранение текста", "Text storage"),
                            "https://github.com/cessen/ropey",
                        ),
                        credit(
                            "JetBrains Mono",
                            t("Шрифт редактора", "Editor font"),
                            "https://www.jetbrains.com/lp/mono/",
                        ),
                    ],
                },
            ],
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
            .unwrap_or_else(|| t("Выбрать…", "Choose…").into());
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
            FontTarget::Terminal => "terminal-font",
        };
        let label: SharedString = match current {
            Some(family) => family.clone().into(),
            None => {
                let default = match target {
                    FontTarget::Ui => Theme::dark().ui_font_family,
                    FontTarget::Editor | FontTarget::Terminal => {
                        let editor = settings::get(cx).editor.font_family.clone();
                        editor
                            .map(SharedString::from)
                            .unwrap_or(Theme::dark().buffer_font_family)
                    }
                };
                crate::tr!("{default} (по умолчанию)", "{default} (default)").into()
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
                            let label = family
                                .clone()
                                .unwrap_or_else(|| t("По умолчанию", "Default").into());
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
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .pb_2()
            .child(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .bg(theme.element_selected)
                    .text_color(theme.text_accent)
                    .child(t("Пользователь", "User")),
            )
            .child(
                button(
                    "edit-file",
                    t("Изменить в settings.toml", "Edit in settings.toml"),
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_settings_file(cx))),
            );

        let mut children = vec![header.into_any_element()];
        if query.is_empty() {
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
            .child(
                div()
                    .w_full()
                    .max_w(px(780.))
                    .flex()
                    .flex_col()
                    .children(children),
            )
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
            .flex_1()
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

fn kbd_owned(keys: String, theme: &Theme) -> impl IntoElement {
    div()
        .px_2()
        .py_0p5()
        .rounded_sm()
        .border_1()
        .border_color(theme.border)
        .bg(theme.element_selected)
        .text_sm()
        .font_family(theme.buffer_font_family.clone())
        .child(keys)
}

/// Shells found on this machine, besides the default one.
fn available_shells() -> Vec<(String, &'static str)> {
    let on_path = |exe: &str| {
        std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(exe).is_file()))
    };
    let mut shells = Vec::new();
    if cfg!(windows) {
        for (exe, label) in [
            ("pwsh.exe", "PowerShell 7"),
            ("powershell.exe", "Windows PowerShell"),
            ("cmd.exe", "Командная строка / cmd"),
            ("wsl.exe", "WSL"),
        ] {
            if on_path(exe) {
                shells.push((exe.to_owned(), label));
            }
        }
        let git_bash = std::path::Path::new(r"C:\Program Files\Git\bin\bash.exe");
        if git_bash.is_file() {
            shells.push((git_bash.display().to_string(), "Git Bash"));
        }
    } else {
        for (exe, label) in [("bash", "bash"), ("zsh", "zsh"), ("fish", "fish")] {
            if on_path(exe) {
                shells.push((exe.to_owned(), label));
            }
        }
    }
    shells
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
