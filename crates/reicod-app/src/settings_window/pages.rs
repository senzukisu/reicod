//! What each page of the settings window shows.

use super::controls::*;
use super::*;

impl SettingsWindow {
    pub(super) fn general_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
        .key(&["general", "autosave"])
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
                .key(&["general", "autosave_delay_ms"])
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
                        ).key(&["general", "check_for_updates"])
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

    pub(super) fn search_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let row = |id: &'static str,
                   title: &'static str,
                   description: &'static str,
                   on: bool,
                   key: &'static str| {
            Row::new(title, toggle(id.into(), on, path(&["search", key]), cx))
                .key(&["search", key])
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
                    ).key(&["files", "show_ignored"])
                    .description(t(
                        "То, что скрывает .gitignore: target, node_modules и т. п. В дереве файлов.",
                        "What .gitignore hides: target, node_modules and so on. In the file tree.",
                    ))],
                },
            ],
        }
    }

    pub(super) fn layout_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
        let l = &s.layout;
        let row = |id: &'static str,
                   title: &'static str,
                   description: &'static str,
                   on: bool,
                   key: &'static str| {
            Row::new(title, toggle(id.into(), on, path(&["layout", key]), cx))
                .key(&["layout", key])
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
                Section {
                    title: t("Стартовый экран", "Start screen").into(),
                    rows: vec![row(
                        "start-snow",
                        t("Снег под Новый год", "Snow around New Year"),
                        t(
                            "С 15 декабря по 10 января, пока не открыт ни один файл.",
                            "December 15 to January 10, while no file is open.",
                        ),
                        l.snow,
                        "snow",
                    )],
                },
            ],
        }
    }

    pub(super) fn git_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
                        ).key(&["git", "branch_button"])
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
                        ).key(&["git", "worktree_button"])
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
                    ).key(&["git", "gutter"])
                    .description(t(
                        "Зелёная полоска — новые строки, синяя — изменённые, красная засечка — удалённые. По сравнению с последним коммитом.",
                        "Green: new lines, blue: changed, a red notch: deleted. Compared with the last commit.",
                    )),
                    Row::new(
                        t("Автор строки", "Inline blame"),
                        toggle("inline-blame".into(), s.git.inline_blame, path(&["git", "inline_blame"]), cx),
                    ).key(&["git", "inline_blame"])
                    .description(t(
                        "В конце строки с курсором: кто и когда её менял и в каком коммите.",
                        "At the end of the cursor line: who changed it, when, and in which commit.",
                    ))],
                },
            ],
        }
    }

    /// Settings and notes through the GitHub account.
    pub(super) fn sync_section(&self, s: &Settings, cx: &mut Context<Self>) -> Section {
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
                ).key(&["sync", "settings"])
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

    pub(super) fn appearance_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
                    .key(&["theme"])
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
                    .key(&["ui", "language"])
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
                        .key(&FontTarget::Ui.path())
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
                        )
                        .key(&["ui", "font_size"]),
                    ],
                },
            ],
        }
    }

    pub(super) fn editor_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
                        ).key(&FontTarget::Editor.path())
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
                        ).key(&["editor", "font_size"]),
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
                        ).key(&["editor", "line_height"])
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
                        ).key(&["editor", "line_numbers"])];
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
                                ).key(&["editor", "relative_line_numbers"])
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
                        ).key(&["editor", "highlight_current_line"]));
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
                        ).key(&["editor", "cursor_shape"]),
                        Row::new(
                            t("Мигание", "Blink"),
                            toggle(
                                "cursor-blink".into(),
                                s.editor.cursor_blink,
                                path(&["editor", "cursor_blink"]),
                                cx,
                            ),
                        ).key(&["editor", "cursor_blink"])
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
                    ).key(&["editor", "scroll_beyond_last_line"])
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
                    ).key(&["editor", "minimap"])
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
                    ).key(&["editor", "tab_size"])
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
    pub(super) fn all_languages(&self, s: &Settings, cx: &App) -> Vec<(String, Vec<String>, bool)> {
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

    pub(super) fn languages_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
    pub(super) fn language_page(
        &self,
        name: &str,
        s: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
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

    pub(super) fn extensions_page(&self, cx: &mut Context<Self>) -> Page {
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

    pub(super) fn discord_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
        ).key(&["discord", "enabled"])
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
            .key(&["discord", "elapsed"])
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

    pub(super) fn ai_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
                .key(&["ai", "default_agent"])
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

    pub(super) fn terminal_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
                        .key(&["terminal", "shell"])
                        .key(&["terminal", "args"])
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
                        )
                        .key(&["terminal", "working_directory"]),
                    ],
                },
                Section {
                    title: t("Шрифт", "Font").into(),
                    rows: vec![
                        Row::new(
                            t("Шрифт", "Font"),
                            self.font_dropdown(FontTarget::Terminal, &s.terminal.font_family, cx),
                        )
                        .key(&FontTarget::Terminal.path())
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
                        )
                        .key(&["terminal", "font_size"]),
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
                        )
                        .key(&["terminal", "line_height"]),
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
                        .key(&["terminal", "cursor_shape"])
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
                        .key(&["terminal", "scrollback"])
                        .description(t(
                            "Сколько строк вывода можно прокрутить назад. Для новых терминалов.",
                            "How many lines you can scroll back. Applies to new terminals.",
                        )),
                    ],
                },
            ],
        }
    }

    pub(super) fn keymap_page(&self, s: &Settings, cx: &mut Context<Self>) -> Page {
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
        .key(&["ui", "keymap"])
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
    pub(super) fn update_row(&self, cx: &mut Context<Self>) -> Row {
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

    pub(super) fn about_page(&self, cx: &mut Context<Self>) -> Page {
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
                include_bytes!("../../../../assets/icon.png").to_vec(),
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
}
