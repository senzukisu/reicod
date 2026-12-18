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

    fn general_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let autosave = match s.general.autosave {
            Autosave::Off => "off",
            Autosave::OnFocusChange => "on_focus_change",
            Autosave::AfterDelay => "after_delay",
        };
        let options = vec![
            ("off".into(), t("Выключено", "Off").into()),
            (
                "on_focus_change".into(),
                t("При уходе из редактора", "On focus change").into(),
            ),
            (
                "after_delay".into(),
                t("После паузы в наборе", "After a delay").into(),
            ),
        ];
        let mut saving = vec![Row::new(
            t("Автосохранение", "Autosave"),
            self.dropdown("autosave", autosave, options, cx, |value, cx| {
                settings::update(cx, |f| f.set(&["general", "autosave"], value.as_ref()))
            }),
        )
        .description(t(
            "Сохранять файлы без Ctrl+S. Новые безымянные вкладки не трогаются.",
            "Save files without Ctrl+S. New untitled tabs are left alone.",
        ))];
        if s.general.autosave == Autosave::AfterDelay {
            saving.push(
                Row::new(
                    t("Пауза", "Delay"),
                    stepper(
                        "autosave-delay",
                        s.general.autosave_delay_ms as i64,
                        250,
                        AUTOSAVE_DELAY_RANGE.0 as i64..=AUTOSAVE_DELAY_RANGE.1 as i64,
                        &["general", "autosave_delay_ms"],
                        |v| format!("{v} ms"),
                        cx,
                    ),
                )
                .description(t(
                    "Сколько ждать после последней правки.",
                    "How long to wait after the last edit.",
                )),
            );
        }
        let mut sections = vec![Section {
            title: t("Сохранение", "Saving").into(),
            rows: saving,
        }];
        if cfg!(windows) {
            let explorer = self.explorer;
            let row = |id: &'static str,
                       title: &'static str,
                       description: &'static str,
                       on: bool,
                       next: reicod_explorer::Targets| {
                Row::new(
                    title,
                    switch(id.into(), on, cx).on_click(cx.listener(move |this, _, _, cx| {
                        crate::anim::mark_toggled(&id.into());
                        this.explorer = next;
                        cx.notify();
                        let label = reicod_explorer::label(crate::i18n::lang().code());
                        cx.background_spawn(async move {
                            if let Ok(exe) = std::env::current_exe() {
                                if let Err(err) = reicod_explorer::set(&exe, label, next) {
                                    log::error!("explorer menu: {err}");
                                }
                            }
                        })
                        .detach();
                    })),
                )
                .description(description)
            };
            sections.push(Section {
                title: t("Проводник Windows", "Windows Explorer").into(),
                rows: vec![
                    row(
                        "explorer-folders",
                        t("«Открыть с помощью ReiCod» для папок", "\"Open with ReiCod\" on folders"),
                        t(
                            "Правый клик по папке или по пустому месту внутри неё.",
                            "Right-click a folder or the empty space inside one.",
                        ),
                        explorer.folders,
                        reicod_explorer::Targets {
                            folders: !explorer.folders,
                            ..explorer
                        },
                    ),
                    row(
                        "explorer-files",
                        t("…и для файлов", "…and on files"),
                        t(
                            "Правый клик по любому файлу. В Windows 11 — в «Показать дополнительные параметры».",
                            "Right-click any file. On Windows 11 it's under \"Show more options\".",
                        ),
                        explorer.files,
                        reicod_explorer::Targets {
                            files: !explorer.files,
                            ..explorer
                        },
                    ),
                ],
            });
        }
        Page {
            hero: None,
            title: t("Общие", "General"),
            sections: sections
                .into_iter()
                .chain([
                Section {
                    title: t("Обновления", "Updates").into(),
                    rows: vec![
                        Row::new(
                            t("Проверять при запуске", "Check at startup"),
                            toggle(
                                "check-updates".into(),
                                s.general.check_for_updates,
                                path(&["general", "check_for_updates"]),
                                cx,
                            ),
                        )
                        .description(t(
                            "Тихо спросить GitHub о новой версии. Скачивается она только по кнопке.",
                            "Quietly ask GitHub for a new version. It only downloads when you click.",
                        )),
                        self.update_row(cx),
                    ],
                },
            ])
                .collect(),
        }
    }

    fn search_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let row = |id: &'static str,
                   title: &'static str,
                   description: &'static str,
                   on: bool,
                   key: &'static str| {
            Row::new(title, toggle(id.into(), on, path(&["search", key]), cx))
                .description(description)
        };
        let on_open = t("Включено сразу при открытии поиска.", "On when Find opens.");
        Page {
            hero: None,
            title: t("Поиск и файлы", "Search & Files"),
            sections: vec![
                Section {
                    title: t("Поиск", "Search").into(),
                    rows: vec![
                        row(
                            "search-case",
                            t("С учётом регистра", "Case sensitive"),
                            on_open,
                            s.search.case_sensitive,
                            "case_sensitive",
                        ),
                        row(
                            "search-smartcase",
                            t("Умный регистр", "Smart case"),
                            t(
                                "Учитывать регистр, только если в запросе есть заглавная буква.",
                                "Match case only when the query has a capital letter.",
                            ),
                            s.search.smartcase,
                            "smartcase",
                        ),
                        row(
                            "search-word",
                            t("Слово целиком", "Whole word"),
                            on_open,
                            s.search.whole_word,
                            "whole_word",
                        ),
                        row(
                            "search-regex",
                            t("Регулярные выражения", "Regex"),
                            on_open,
                            s.search.regex,
                            "regex",
                        ),
                        row(
                            "search-wrap",
                            t("По кругу", "Wrap around"),
                            t(
                                "После последнего совпадения перейти к первому.",
                                "After the last match, go back to the first.",
                            ),
                            s.search.wrap,
                            "wrap",
                        ),
                    ],
                },
                Section {
                    title: t("Файлы", "Files").into(),
                    rows: vec![Row::new(
                        t("Показывать игнорируемые", "Show ignored files"),
                        toggle(
                            "show-ignored".into(),
                            s.files.show_ignored,
                            path(&["files", "show_ignored"]),
                            cx,
                        ),
                    )
                    .description(t(
                        "То, что скрывает .gitignore: target, node_modules и т. п. В дереве файлов.",
                        "What .gitignore hides: target, node_modules and so on. In the file tree.",
                    ))],
                },
            ],
        }
    }

    fn layout_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let l = &s.layout;
        let row = |id: &'static str,
                   title: &'static str,
                   description: &'static str,
                   on: bool,
                   key: &'static str| {
            Row::new(title, toggle(id.into(), on, path(&["layout", key]), cx))
                .description(description)
        };
        let mut status = vec![row(
            "status-bar",
            t("Строка состояния", "Status bar"),
            t("Полоса внизу окна.", "The bar at the bottom of the window."),
            l.status_bar,
            "status_bar",
        )];
        if l.status_bar {
            status.extend([
                row(
                    "status-position",
                    t("Позиция курсора", "Cursor position"),
                    t(
                        "Строка, колонка и сколько выделено.",
                        "Line, column and how much is selected.",
                    ),
                    l.cursor_position,
                    "cursor_position",
                ),
                row(
                    "status-endings",
                    t("Концы строк", "Line endings"),
                    t("LF или CRLF.", "LF or CRLF."),
                    l.line_endings,
                    "line_endings",
                ),
                row(
                    "status-encoding",
                    t("Кодировка", "Encoding"),
                    "UTF-8",
                    l.encoding,
                    "encoding",
                ),
                row(
                    "status-language",
                    t("Язык файла", "File language"),
                    "Rust, Python, Markdown…",
                    l.language,
                    "language",
                ),
            ]);
        }
        Page {
            hero: None,
            title: t("Окно и панели", "Window & Layout"),
            sections: vec![
                Section {
                    title: t("Заголовок", "Title bar").into(),
                    rows: vec![
                        row(
                            "title-project",
                            t("Кнопка проекта", "Project button"),
                            t(
                                "Имя открытой папки; по клику — открыть другую.",
                                "The open folder; click to open another.",
                            ),
                            l.project_button,
                            "project_button",
                        ),
                        row(
                            "title-account",
                            t("Аккаунт", "Account"),
                            t(
                                "Аватар или «Войти» справа.",
                                "The avatar or Sign in on the right.",
                            ),
                            l.account_button,
                            "account_button",
                        ),
                    ],
                },
                Section {
                    title: t("Строка состояния", "Status bar").into(),
                    rows: status,
                },
            ],
        }
    }

    fn git_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        Page {
            hero: None,
            title: t("Контроль версий", "Version Control"),
            sections: vec![
                Section {
                    title: t("Заголовок", "Title bar").into(),
                    rows: vec![
                        Row::new(
                            t("Кнопка ветки", "Branch button"),
                            toggle(
                                "git-branch".into(),
                                s.git.branch_button,
                                path(&["git", "branch_button"]),
                                cx,
                            ),
                        )
                        .description(t(
                            "Текущая ветка; по клику — переключить, создать, stash.",
                            "The current branch; click to switch, create or stash.",
                        )),
                        Row::new(
                            t("Кнопка worktree", "Worktree button"),
                            toggle(
                                "git-worktree".into(),
                                s.git.worktree_button,
                                path(&["git", "worktree_button"]),
                                cx,
                            ),
                        )
                        .description(t(
                            "Другие рабочие копии репозитория.",
                            "Other working copies of the repository.",
                        )),
                    ],
                },
                self.sync_section(s, cx),
                Section {
                    title: t("Редактор", "Editor").into(),
                    rows: vec![Row::new(
                        t("Изменения у номеров строк", "Git gutter"),
                        toggle("git-gutter".into(), s.git.gutter, path(&["git", "gutter"]), cx),
                    )
                    .description(t(
                        "Зелёная полоска — новые строки, синяя — изменённые, красная засечка — удалённые. По сравнению с последним коммитом.",
                        "Green: new lines, blue: changed, a red notch: deleted. Compared with the last commit.",
                    )),
                    Row::new(
                        t("Автор строки", "Inline blame"),
                        toggle("inline-blame".into(), s.git.inline_blame, path(&["git", "inline_blame"]), cx),
                    )
                    .description(t(
                        "В конце строки с курсором: кто и когда её менял и в каком коммите.",
                        "At the end of the cursor line: who changed it, when, and in which commit.",
                    ))],
                },
            ],
        }
    }

    /// Settings and notes through the GitHub account.
    fn sync_section(&self, s: &Settings, cx: &mut Context<Self>) -> Section {
        let theme = theme(cx).clone();
        let signed_in = crate::account::account(cx).read(cx).session().is_some();
        let folder = crate::sync::notes_folder(cx)
            .map(|f| f.display().to_string())
            .unwrap_or_default();
        let status = if signed_in {
            crate::sync::settings_status(cx).unwrap_or_default()
        } else {
            t(
                "Работает после входа через GitHub (аватар справа вверху).",
                "Works once you sign in with GitHub (the avatar at the top right).",
            )
            .to_owned()
        };
        let workspace = self.workspace;
        let open_notes =
            button("sync-notes-open", t("Открыть", "Open"), &theme).on_click(move |_, _, cx| {
                let _ = workspace.update(cx, |workspace, window, cx| {
                    workspace.open_my_notes(&crate::workspace::OpenMyNotes, window, cx)
                });
            });
        let sync_now = button("sync-settings-now", t("Сейчас", "Now"), &theme)
            .on_click(|_, _, cx| crate::sync::sync_settings(cx));
        Section {
            title: t("Синхронизация через GitHub", "Sync through GitHub").into(),
            rows: vec![
                Row::new(
                    t("Настройки", "Settings"),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(signed_in && s.sync.settings, |el| el.child(sync_now))
                        .child(toggle(
                            "sync-settings".into(),
                            s.sync.settings,
                            path(&["sync", "settings"]),
                            cx,
                        )),
                )
                .description(SharedString::from(format!(
                    "{} {status}",
                    t(
                        "settings.toml в секретном gist — одинаковые настройки на всех компьютерах. Прежний файл остаётся рядом как settings.toml.bak.",
                        "settings.toml in a secret gist: the same settings on every computer. The previous file stays next to it as settings.toml.bak.",
                    )
                ))),
                Row::new(t("Мои заметки", "My notes"), open_notes).description(SharedString::from(
                    format!(
                        "{} {} {folder}",
                        t(
                            "Папка, которая синхронизируется с вашим приватным репозиторием reicod-notes: после сохранения и при возвращении в окно. Другая папка — [sync] notes_folder.",
                            "A folder synced with your private reicod-notes repository, after saving and when you come back to the window. Another folder: [sync] notes_folder.",
                        ),
                        t("Сейчас:", "Now:")
                    ),
                )),
                Row::new(
                    t("Публикация заметок", "Publishing notes"),
                    div(),
                )
                .description(t(
                    "Файл → «Опубликовать заметку на сайте»: секретный gist, который открывается на сайте ReiCod только по ссылке. Ссылка копируется сама. Убрать — командой «Убрать заметку с сайта».",
                    "File → Publish the note on the website: a secret gist the ReiCod website opens by its link only. The link is copied for you. Take it down with \"Take the note off the website\".",
                )),
            ],
        }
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
            ("uk".into(), "Українська".into()),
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
                    title: t("Номера строк", "Line numbers").into(),
                    rows: {
                        let mut rows = vec![Row::new(
                            t("Показывать", "Show"),
                            toggle(
                                "line-numbers".into(),
                                s.editor.line_numbers,
                                path(&["editor", "line_numbers"]),
                                cx,
                            ),
                        )];
                        if s.editor.line_numbers {
                            rows.push(
                                Row::new(
                                    t("Относительные", "Relative"),
                                    toggle(
                                        "relative-numbers".into(),
                                        s.editor.relative_line_numbers,
                                        path(&["editor", "relative_line_numbers"]),
                                        cx,
                                    ),
                                )
                                .description(t(
                                    "Расстояние от строки с курсором, удобно для прыжков.",
                                    "Distance from the cursor line, handy for jumps.",
                                )),
                            );
                        }
                        rows.push(Row::new(
                            t("Подсветка текущей строки", "Highlight current line"),
                            toggle(
                                "current-line".into(),
                                s.editor.highlight_current_line,
                                path(&["editor", "highlight_current_line"]),
                                cx,
                            ),
                        ));
                        rows
                    },
                },
                Section {
                    title: t("Курсор", "Cursor").into(),
                    rows: vec![
                        Row::new(
                            t("Форма", "Shape"),
                            self.dropdown(
                                "cursor-shape",
                                match s.editor.cursor_shape {
                                    CursorShape::Bar => "bar",
                                    CursorShape::Block => "block",
                                    CursorShape::Underline => "underline",
                                },
                                vec![
                                    ("bar".into(), t("Черта", "Bar").into()),
                                    ("block".into(), t("Блок", "Block").into()),
                                    ("underline".into(), t("Подчёркивание", "Underline").into()),
                                ],
                                cx,
                                |value, cx| {
                                    settings::update(cx, |f| {
                                        f.set(&["editor", "cursor_shape"], value.as_ref())
                                    })
                                },
                            ),
                        ),
                        Row::new(
                            t("Мигание", "Blink"),
                            toggle(
                                "cursor-blink".into(),
                                s.editor.cursor_blink,
                                path(&["editor", "cursor_blink"]),
                                cx,
                            ),
                        )
                        .description(t(
                            "Пока печатаете, курсор не мигает.",
                            "The cursor holds still while you type.",
                        )),
                    ],
                },
                Section {
                    title: t("Прокрутка", "Scrolling").into(),
                    rows: vec![
                        Row::new(
                        t("За последнюю строку", "Beyond the last line"),
                        toggle(
                            "scroll-beyond".into(),
                            s.editor.scroll_beyond_last_line,
                            path(&["editor", "scroll_beyond_last_line"]),
                            cx,
                        ),
                    )
                    .description(t(
                        "Последнюю строку можно поднять к верху окна.",
                        "The last line can scroll up to the top.",
                    )),
                    Row::new(
                        t("Миникарта", "Minimap"),
                        toggle(
                            "minimap".into(),
                            s.editor.minimap,
                            path(&["editor", "minimap"]),
                            cx,
                        ),
                    )
                    .description(t(
                        "Весь файл в миниатюре справа. Клик переносит к месту.",
                        "The whole file in miniature on the right. Click to jump there.",
                    ))],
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

    /// Every language, built-in and the user's, with its file types.
    fn all_languages(&self, s: &Settings, cx: &App) -> Vec<(String, Vec<String>, bool)> {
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
        for (name, suffixes, _) in &mut languages {
            suffixes.extend(s.language(name).path_suffixes);
        }
        languages.sort_by_key(|(name, ..)| name.to_lowercase());
        languages
    }

    fn languages_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let theme = theme(cx).clone();
        let rows = self
            .all_languages(s, cx)
            .into_iter()
            .map(|(name, suffixes, user)| {
                let language = s.language(&name);
                let mut notes = vec![files_label(&suffixes)];
                if !language.enabled {
                    notes.push(t("подсветка выключена", "highlighting off").to_owned());
                }
                if let Some(tab) = language.tab_size {
                    notes.push(crate::tr!(
                        "табуляция {tab}",
                        "tab size {tab}",
                        "табуляція {tab}"
                    ));
                }
                let title = if user {
                    crate::tr!("{name} · свой", "{name} · custom", "{name} · своя")
                } else {
                    name.clone()
                };
                let open = name.clone();
                Row::new(
                    title,
                    button(
                        format!("configure-{name}"),
                        t("Настроить  ›", "Configure  ›"),
                        &theme,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.language = Some(open.clone());
                        this.content_scroll.set_offset(Default::default());
                        cx.notify();
                    })),
                )
                .description(notes.join("  ·  "))
            })
            .collect();
        Page {
            hero: None,
            title: t("Языки", "Languages"),
            sections: vec![Section {
                title: t("Языки", "Languages").into(),
                rows,
            }],
        }
    }

    /// Languages › one language.
    fn language_page(&self, name: &str, s: &Settings, cx: &mut Context<Self>) -> Vec<Section> {
        let theme = theme(cx).clone();
        let language = s.language(name);
        let suffixes = self
            .all_languages(s, cx)
            .into_iter()
            .find(|(n, ..)| n == name)
            .map(|(_, suffixes, _)| suffixes)
            .unwrap_or_default();
        let key = |k: &str| vec!["languages".to_owned(), name.to_owned(), k.to_owned()];
        let mut indent = vec![Row::new(
            t("Ширина табуляции", "Tab size"),
            int_stepper(
                format!("tab-{name}").into(),
                s.tab_size(Some(name)),
                &["languages", name, "tab_size"],
                cx,
            ),
        )
        .description(if language.tab_size.is_none() {
            crate::tr!(
                "Как в редакторе ({}).",
                "Same as the editor ({}).",
                "Як у редакторі ({}).",
                s.editor.tab_size
            )
        } else {
            t("Своя для этого языка.", "Set for this language.").to_owned()
        })];
        if language.tab_size.is_some() {
            let path = key("tab_size");
            indent.push(Row::new(
                t("Как в редакторе", "Use the editor's"),
                button(format!("reset-tab-{name}"), t("Сбросить", "Reset"), &theme).on_click(
                    move |_, _, cx| {
                        let keys: Vec<&str> = path.iter().map(String::as_str).collect();
                        settings::update(cx, |f| f.remove(&keys))
                    },
                ),
            ));
        }
        vec![
            Section {
                title: t("Подсветка", "Highlighting").into(),
                rows: vec![Row::new(
                    t("Подсветка синтаксиса", "Syntax highlighting"),
                    toggle(
                        format!("enabled-{name}").into(),
                        language.enabled,
                        key("enabled"),
                        cx,
                    ),
                )
                .description(t(
                    "Цвета для ключевых слов, строк и комментариев.",
                    "Colors for keywords, strings and comments.",
                ))],
            },
            Section {
                title: t("Отступы", "Indentation").into(),
                rows: indent,
            },
            Section {
                title: t("Файлы", "Files").into(),
                rows: vec![
                    Row::new(t("Расширения", "Extensions"), div()).description(crate::tr!(
                        "{}. Свои добавляются через path_suffixes в [languages.{name}] в settings.toml.",
                        "{}. Add more with path_suffixes under [languages.{name}] in settings.toml.", "{}. Свої додаються через path_suffixes у [languages.{name}] у settings.toml.",
                        files_label(&suffixes)
                    )),
                ],
            },
        ]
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
                    "{shown}. A language is a folder with config.toml and highlights.scm.",
                    "{shown}. Мова — папка з config.toml і highlights.scm."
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
                    "grammar {grammar}, files: {files}",
                    "граматика {grammar}, файли: {files}"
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

    fn discord_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let theme = theme(cx).clone();
        let d = &s.discord;
        let input = |name: &str| -> AnyElement {
            let input = self
                .discord
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, input)| input.clone())
                .expect("a field for every name");
            div()
                .w(px(320.))
                .h(px(30.))
                .px_2()
                .flex()
                .items_center()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .child(input)
                .into_any_element()
        };
        let row = |name: &'static str, title: &'static str, description: &'static str| {
            Row::new(title, input(name)).description(description)
        };

        // how it will look on the profile
        let (details, line2, large_text) = crate::discord::preview(cx);
        let on = crate::discord::enabled(d);
        let hero = div()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.panel_background)
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(t("Так это увидят в Discord", "What people see in Discord")),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(
                        gpui::img(crate::discord::field(d, "large_image"))
                            .size(px(64.))
                            .rounded_lg()
                            .flex_none(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .text_sm()
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("ReiCod"),
                            )
                            .when(!details.is_empty(), |el| el.child(details))
                            .when(!line2.is_empty(), |el| {
                                el.child(div().text_color(theme.text_muted).child(line2))
                            })
                            .child(div().text_xs().text_color(theme.text_muted).child(
                                if d.elapsed == Some(reicod_settings::Elapsed::Off) {
                                    large_text
                                } else {
                                    format!("00:42 {}", t("прошло", "elapsed"))
                                },
                            )),
                    ),
            )
            .when(!on, |el| {
                el.opacity(0.5).child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(t("Выключено", "Turned off")),
                )
            })
            .into_any_element();

        let needs_id = crate::discord::client_id(d).is_empty();
        let mut general = vec![Row::new(
            t("Показывать в Discord", "Show in Discord"),
            toggle("discord-enabled".into(), on, path(&["discord", "enabled"]), cx),
        )
        .description(if needs_id {
            t(
                "Укажите Application ID своего приложения Discord ниже — без него Discord не примет статус.",
                "Enter the Application ID of your Discord app below; Discord won't take a status without one.",
            )
        } else {
            t(
                "Discord должен быть запущен на этом компьютере. Обновляется не чаще раза в 4 секунды.",
                "Discord must be running on this computer. Updates at most every 4 seconds.",
            )
        })];
        let elapsed = match d.elapsed.unwrap_or_default() {
            reicod_settings::Elapsed::App => "app",
            reicod_settings::Elapsed::File => "file",
            reicod_settings::Elapsed::Off => "off",
        };
        general.push(
            Row::new(
                t("Таймер", "Timer"),
                self.dropdown(
                    "discord-elapsed",
                    elapsed,
                    vec![
                        (
                            "app".into(),
                            t("С запуска ReiCod", "Since ReiCod started").into(),
                        ),
                        (
                            "file".into(),
                            t("С открытия файла", "Since the file opened").into(),
                        ),
                        ("off".into(), t("Не показывать", "Hidden").into()),
                    ],
                    cx,
                    |value, cx| {
                        settings::update(cx, |f| f.set(&["discord", "elapsed"], value.as_ref()))
                    },
                ),
            )
            .description(t(
                "«00:42 прошло» под статусом.",
                "\"00:42 elapsed\" under the status.",
            )),
        );

        let mut variables = Vec::new();
        for (name, ru, en) in reicod_discord::VARIABLES {
            let token = format!("{{{name}}}");
            let copy = token.clone();
            variables.push(
                Row::new(
                    token,
                    button(
                        format!("discord-var-{name}"),
                        t("Копировать", "Copy"),
                        &theme,
                    )
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()))
                    }),
                )
                .description(t(ru, en)),
            );
        }
        variables.push(
            Row::new("[ … ]", div()).description(t(
                "Часть в скобках пропадает, если переменная внутри пустая: «Проект {project}[ · {branch}]» без git — просто «Проект reicod».",
                "A bracketed part disappears when a variable inside is empty: \"In {project}[ · {branch}]\" outside git is just \"In reicod\".",
            )),
        );

        let inputs: Vec<Entity<TextInput>> = self.discord.iter().map(|(_, i)| i.clone()).collect();
        let reset =
            button("discord-reset", t("Сбросить", "Reset"), &theme).on_click(move |_, _, cx| {
                settings::update(cx, |f| {
                    for name in crate::discord::FIELDS {
                        f.remove(&["discord", name]);
                    }
                    f.remove(&["discord", "elapsed"]);
                });
                for input in &inputs {
                    input.update(cx, |input, cx| input.clear(cx));
                }
            });

        Page {
            hero: Some(hero),
            title: "Discord",
            sections: vec![
                Section {
                    title: t("Статус", "Status").into(),
                    rows: general,
                },
                Section {
                    title: t("Текст", "Text").into(),
                    rows: vec![
                        row("details", t("Первая строка", "First line"), t("Пока открыт файл.", "While a file is open.")),
                        row("state", t("Вторая строка", "Second line"), t("Пока открыт файл.", "While a file is open.")),
                        row("idle_details", t("Первая строка без файла", "First line, no file"), t("Когда ни один файл не открыт.", "When no file is open.")),
                        row("idle_state", t("Вторая строка без файла", "Second line, no file"), t("Когда ни один файл не открыт.", "When no file is open.")),
                    ],
                },
                Section {
                    title: t("Картинки", "Images").into(),
                    rows: vec![
                        row("large_image", t("Большая картинка", "Large image"), t("Ссылка https или ключ картинки вашего приложения Discord.", "An https link, or an image key of your Discord app.")),
                        row("large_text", t("Подсказка большой картинки", "Large image tooltip"), t("Видна при наведении.", "Shown on hover.")),
                        row("small_image", t("Маленькая картинка", "Small image"), t("В углу большой. Можно оставить пустой.", "In the corner of the large one. Can stay empty.")),
                        row("small_text", t("Подсказка маленькой картинки", "Small image tooltip"), t("Например, {language}.", "For example, {language}.")),
                    ],
                },
                Section {
                    title: t("Кнопки", "Buttons").into(),
                    rows: vec![
                        row("button1_label", t("Кнопка 1", "Button 1"), t("Текст, до 32 символов. Свои кнопки вы сами не видите — только другие.", "Up to 32 characters. Others see your buttons; you don't.")),
                        row("button1_url", t("Ссылка кнопки 1", "Button 1 link"), "https://…"),
                        row("button2_label", t("Кнопка 2", "Button 2"), t("Пустая — без второй кнопки.", "Leave empty for no second button.")),
                        row("button2_url", t("Ссылка кнопки 2", "Button 2 link"), "https://…"),
                    ],
                },
                Section {
                    title: t("Своё приложение Discord", "Your own Discord app").into(),
                    rows: vec![row(
                        "client_id",
                        "Application ID",
                        t(
                            "Пусто — приложение ReiCod. Своё: discord.com/developers → New Application; его название станет заголовком статуса, а загруженные картинки — ключами для полей выше.",
                            "Empty means ReiCod's app. Your own: discord.com/developers → New Application; its name becomes the status title, and images you upload there become keys for the fields above.",
                        ),
                    )],
                },
                Section {
                    title: t("Переменные", "Variables").into(),
                    rows: variables,
                },
                Section {
                    title: t("Сброс", "Reset").into(),
                    rows: vec![Row::new(t("Вернуть всё как было", "Back to the defaults"), reset).description(t(
                        "Тексты, картинки, кнопки и таймер станут стандартными. Включено или выключено — не меняется.",
                        "Text, images, buttons and the timer go back to the defaults. On or off stays as it is.",
                    ))],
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
                        "From the {var} environment variable.",
                        "Зі змінної середовища {var}."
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
                        "Set the {var} environment variable and restart ReiCod.",
                        "Задайте змінну середовища {var} і перезапустіть ReiCod."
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
                "Default ({default_program})",
                "Типово ({default_program})"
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
                    rows: vec![
                        Row::new(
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
                            "Новые терминалы (Ctrl+`) запускают эту программу.",
                            "New terminals (Ctrl+`) run this program.",
                        )),
                        Row::new(
                            t("Рабочая папка", "Working directory"),
                            self.dropdown(
                                "terminal-cwd",
                                match s.terminal.working_directory {
                                    WorkingDirectory::Project => "project",
                                    WorkingDirectory::Home => "home",
                                },
                                vec![
                                    (
                                        "project".into(),
                                        t("Папка проекта", "Project folder").into(),
                                    ),
                                    ("home".into(), t("Домашняя папка", "Home folder").into()),
                                ],
                                cx,
                                |value, cx| {
                                    settings::update(cx, |f| {
                                        f.set(&["terminal", "working_directory"], value.as_ref())
                                    })
                                },
                            ),
                        ),
                    ],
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
                        Row::new(
                            t("Межстрочный интервал", "Line height"),
                            float_stepper(
                                "terminal-line-height",
                                s.terminal.line_height,
                                0.1,
                                LINE_HEIGHT_RANGE,
                                &["terminal", "line_height"],
                                cx,
                            ),
                        ),
                    ],
                },
                Section {
                    title: t("Отображение", "Display").into(),
                    rows: vec![
                        Row::new(
                            t("Курсор", "Cursor"),
                            self.dropdown(
                                "terminal-cursor",
                                match s.terminal.cursor_shape {
                                    TerminalCursor::Block => "block",
                                    TerminalCursor::Bar => "bar",
                                    TerminalCursor::Underline => "underline",
                                },
                                vec![
                                    ("block".into(), t("Блок", "Block").into()),
                                    ("bar".into(), t("Черта", "Bar").into()),
                                    ("underline".into(), t("Подчёркивание", "Underline").into()),
                                ],
                                cx,
                                |value, cx| {
                                    settings::update(cx, |f| {
                                        f.set(&["terminal", "cursor_shape"], value.as_ref())
                                    })
                                },
                            ),
                        )
                        .description(t(
                            "Пока программа вроде vim не попросит другой. Для новых терминалов.",
                            "Until a program like vim asks for another. Applies to new terminals.",
                        )),
                        Row::new(
                            t("История", "Scrollback"),
                            stepper(
                                "scrollback",
                                s.terminal.scrollback as i64,
                                1000,
                                SCROLLBACK_RANGE.0 as i64..=SCROLLBACK_RANGE.1 as i64,
                                &["terminal", "scrollback"],
                                |v| crate::tr!("{v} строк", "{v} lines", "{v} рядків"),
                                cx,
                            ),
                        )
                        .description(t(
                            "Сколько строк вывода можно прокрутить назад. Для новых терминалов.",
                            "How many lines you can scroll back. Applies to new terminals.",
                        )),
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
                crate::tr!(
                    "Установлена версия {}.",
                    "You have version {}.",
                    "Установлено версію {}.",
                    VERSION
                )
                .into(),
            ),
            State::Checking => (
                div()
                    .text_color(theme.text_muted)
                    .child(t("Проверяем…", "Checking…"))
                    .into_any_element(),
                crate::tr!(
                    "Установлена версия {}.",
                    "You have version {}.",
                    "Установлено версію {}.",
                    VERSION
                )
                .into(),
            ),
            State::UpToDate => (
                action("update-check", t("Проверить", "Check"), |u, cx| {
                    u.check_now(cx)
                })
                .into_any_element(),
                crate::tr!(
                    "{} — последняя версия.",
                    "{} is the latest version.",
                    "{} — остання версія.",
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
                    "Вийшла версія {}, у вас {}.",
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
                    crate::tr!(
                        "Загружаем {}…",
                        "Downloading {}…",
                        "Завантажуємо {}…",
                        release.version()
                    )
                    .into(),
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
                    "Версію {} завантажено. ReiCod перезапуститься вже оновленим.",
                    release.version()
                )
                .into(),
            ),
            State::Failed(err) => (
                action("update-check", t("Ещё раз", "Try again"), |u, cx| {
                    u.check_now(cx)
                })
                .into_any_element(),
                crate::tr!(
                    "Не получилось: {}",
                    "Didn't work: {}",
                    "Не вдалося: {}",
                    err
                )
                .into(),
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

        // --- the card on top ---
        let icon = crate::anim::page(
            gpui::img(std::sync::Arc::new(gpui::Image::from_bytes(
                gpui::ImageFormat::Png,
                include_bytes!("../../../assets/icon.png").to_vec(),
            )))
            .size(px(96.)),
            "about-icon",
        );
        let chip = |text: String, accent: bool| {
            div()
                .px_2()
                .py_0p5()
                .rounded_md()
                .text_xs()
                .border_1()
                .border_color(if accent {
                    theme.text_accent.opacity(0.5)
                } else {
                    theme.border
                })
                .text_color(if accent {
                    theme.text_accent
                } else {
                    theme.text_muted
                })
                .child(text)
        };
        let hero = div()
            .mt_6()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.panel_background)
            .overflow_hidden()
            .child(
                // a thin accent line, the only color on the page
                div().h(px(2.)).w_full().bg(theme.text_accent.opacity(0.7)),
            )
            .child(
                div().p_6().flex().flex_col().gap_5().child(
                    div().flex().items_center().gap_6().child(icon).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(div().text_2xl().child("ReiCod"))
                                    .child(chip(VERSION.to_owned(), false))
                                    .child(chip(format!("«{}»", crate::RELEASE_NAME), true)),
                            )
                            .child(div().text_color(theme.text_muted).child(t(
                                "Код и заметки о нём — в одном быстром окне.",
                                "Your code and the notes about it, in one fast window.",
                            )))
                            .child(
                                div()
                                    .pt_1()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(link(
                                        "about-site",
                                        t("Сайт", "Website"),
                                        "https://senzukisu.github.io/reicod/".to_owned(),
                                    ))
                                    .child(link("about-github", "GitHub", repo.to_owned()))
                                    .child(
                                        button(
                                            "about-changes",
                                            t("Что нового", "What's new"),
                                            &theme,
                                        )
                                        .on_click(|_, _, cx| crate::whats_new::open(cx)),
                                    )
                                    .child(link(
                                        "about-issue",
                                        t("Сообщить об ошибке", "Report a bug"),
                                        format!("{repo}/issues/new"),
                                    )),
                            ),
                    ),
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
                            t("Программа", "Program folder"),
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
                                "GPU-accelerated UI from Zed",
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
                Section {
                    title: t("Лицензия", "License").into(),
                    rows: vec![Row::new(
                        "MIT",
                        link(
                            "about-license",
                            t("Текст", "Read"),
                            format!("{repo}/blob/main/LICENSE"),
                        ),
                    )
                    .description(t(
                        "Читайте, меняйте, распространяйте. © 2026 Senzuki.",
                        "Read it, change it, share it. © 2026 Senzuki.",
                    ))],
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
                crate::tr!(
                    "{default} (по умолчанию)",
                    "{default} (default)",
                    "{default} (типово)"
                )
                .into()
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
                    deferred(anchored().snap_to_window_with_margin(px(8.)).child(
                        crate::anim::appear(list, ElementId::Name(format!("{id}-in").into())),
                    ))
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

fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

/// ".rs  .rs.in  Cargo.lock"
fn files_label(suffixes: &[String]) -> String {
    suffixes
        .iter()
        .map(|s| {
            if s.contains('.') || s.starts_with(char::is_uppercase) {
                s.clone()
            } else {
                format!(".{s}")
            }
        })
        .collect::<Vec<_>>()
        .join("  ")
}

/// − value + for a whole number with its own step and range.
fn stepper(
    id: &'static str,
    value: i64,
    step: i64,
    range: std::ops::RangeInclusive<i64>,
    path: &'static [&'static str],
    label: impl Fn(i64) -> String,
    cx: &App,
) -> impl IntoElement {
    let (min, max) = (*range.start(), *range.end());
    let set = move |next: i64| {
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            settings::update(cx, |f| f.set(path, next.clamp(min, max)))
        }
    };
    let (dec, inc) = stepper_buttons(id, theme(cx));
    stepper_frame(theme(cx))
        .child(dec.on_click(set(value - step)))
        .child(
            div()
                .min_w(px(90.))
                .px_2()
                .flex()
                .justify_center()
                .child(label(value)),
        )
        .child(inc.on_click(set(value + step)))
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

/// A switch bound to a settings key.
fn toggle(id: SharedString, on: bool, path: Vec<String>, cx: &App) -> impl IntoElement {
    let clicked = id.clone();
    switch(id, on, cx).on_click(move |_, _, cx| {
        crate::anim::mark_toggled(&clicked);
        let keys: Vec<&str> = path.iter().map(String::as_str).collect();
        settings::update(cx, |f| f.set(&keys, !on));
    })
}

/// The switch itself; the caller decides what a click does.
fn switch(id: SharedString, on: bool, cx: &App) -> gpui::Stateful<gpui::Div> {
    let theme = theme(cx);
    // 40 wide, minus the border, the padding and the 14px knob
    const TRAVEL: f32 = 40. - 2. - 6. - 14.;
    let knob =
        div()
            .size(px(14.))
            .rounded_full()
            .bg(if on { gpui::white() } else { theme.text_muted });
    let knob = if crate::anim::was_toggled(&id) {
        crate::anim::slide(
            knob,
            ElementId::Name(format!("{id}-{on}").into()),
            on,
            TRAVEL,
        )
        .into_any_element()
    } else {
        knob.when(on, |el| el.ml(px(TRAVEL))).into_any_element()
    };
    div()
        .id(ElementId::Name(id))
        .w(px(40.))
        .h(px(22.))
        .p(px(3.))
        .flex()
        .rounded_full()
        .cursor_pointer()
        .border_1()
        .border_color(theme.border)
        .bg(if on {
            theme.text_accent.opacity(0.55)
        } else {
            theme.element_selected
        })
        .child(knob)
}
