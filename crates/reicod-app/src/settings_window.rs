//! Settings window. Every control writes straight to settings.toml; text fields
//! (models, endpoints) are edited in the file for now.

use std::ops::Range;
use std::path::Path;

use gpui::{
    div, prelude::*, px, size, uniform_list, AnyElement, App, Bounds, ClickEvent, Context,
    ElementId, FocusHandle, Focusable, Global, SharedString, TitlebarOptions,
    UniformListScrollHandle, Window, WindowBounds, WindowControlArea, WindowHandle, WindowOptions,
};
use reicod_settings::{
    KeyStatus, Provider, Settings, ThemeMode, FONT_SIZE_RANGE, LINE_HEIGHT_RANGE, TAB_SIZE_RANGE,
};
use reicod_syntax::LanguageRegistry;
use reicod_ui::{theme, Theme};

use crate::settings;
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

    let bounds = Bounds::centered(None, size(px(920.), px(680.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Настройки — ReiCod".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(size(px(640.), px(420.))),
        ..Default::default()
    };
    let window = cx.open_window(options, move |_, cx| {
        cx.new(|cx| SettingsWindow::new(workspace, cx))
    });
    cx.spawn(async move |cx| {
        let handle = window.await?;
        cx.update(|cx| cx.set_global(OpenSettingsWindow(handle)));
        anyhow::Ok(())
    })
    .detach_and_log_err(cx);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Appearance,
    Editor,
    Languages,
    Extensions,
    Ai,
}

impl Section {
    const ALL: [Section; 5] = [
        Section::Appearance,
        Section::Editor,
        Section::Languages,
        Section::Extensions,
        Section::Ai,
    ];

    fn title(self) -> &'static str {
        match self {
            Section::Appearance => "Внешний вид",
            Section::Editor => "Редактор",
            Section::Languages => "Языки",
            Section::Extensions => "Расширения",
            Section::Ai => "ИИ-агенты",
        }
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
    section: Section,
    font_picker: Option<FontTarget>,
    fonts: Vec<SharedString>,
    fonts_scroll: UniformListScrollHandle,
}

impl SettingsWindow {
    fn new(workspace: WindowHandle<Workspace>, cx: &mut Context<Self>) -> Self {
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
            section: Section::Appearance,
            font_picker: None,
            fonts,
            fonts_scroll: UniformListScrollHandle::new(),
        }
    }

    fn open_settings_file(&self, cx: &mut App) {
        let _ = self.workspace.update(cx, |workspace, window, cx| {
            workspace.open_settings_in_editor(window, cx);
            window.activate_window();
        });
    }

    fn render_title_bar(&self, window: &mut Window, cx: &App) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .h(px(title_bar::HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .bg(theme.title_bar_background)
            .border_b_1()
            .border_color(theme.border)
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

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let mut list = div()
            .w(px(200.))
            .flex_none()
            .h_full()
            .p_2()
            .flex()
            .flex_col()
            .gap_0p5()
            .bg(theme.panel_background)
            .border_r_1()
            .border_color(theme.border);
        for section in Section::ALL {
            let selected = section == self.section;
            list = list.child(
                div()
                    .id(section.title())
                    .h(px(30.))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .cursor_pointer()
                    .text_color(if selected {
                        theme.text
                    } else {
                        theme.text_muted
                    })
                    .when(selected, |el| el.bg(theme.element_selected))
                    .hover(|el| el.bg(theme.element_hover))
                    .child(section.title())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = section;
                        this.font_picker = None;
                        cx.notify();
                    })),
            );
        }
        list.child(div().flex_1()).child(
            link("open-file", "Открыть settings.toml", &theme)
                .on_click(cx.listener(|this, _, _, cx| this.open_settings_file(cx))),
        )
    }

    fn render_appearance(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = theme(cx).clone();
        vec![
            row(
                "Тема",
                None::<&str>,
                segmented(
                    "theme",
                    &[("Тёмная", "dark"), ("Светлая", "light")],
                    match s.theme {
                        ThemeMode::Dark => "dark",
                        ThemeMode::Light => "light",
                    },
                    |value, cx| settings::update(cx, |f| f.set(&["theme"], value)),
                    &theme,
                ),
                &theme,
            ),
            self.font_row("Шрифт интерфейса", FontTarget::Ui, &s.ui.font_family, cx),
            row(
                "Размер шрифта интерфейса",
                None::<&str>,
                stepper(
                    "ui-size",
                    format!("{}", s.ui.font_size),
                    s.ui.font_size,
                    1.0,
                    FONT_SIZE_RANGE,
                    &["ui", "font_size"],
                    &theme,
                ),
                &theme,
            ),
        ]
    }

    fn render_editor(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = theme(cx).clone();
        let tab = s.editor.tab_size as f32;
        vec![
            self.font_row(
                "Шрифт редактора",
                FontTarget::Editor,
                &s.editor.font_family,
                cx,
            ),
            row(
                "Размер шрифта",
                None::<&str>,
                stepper(
                    "editor-size",
                    format!("{}", s.editor.font_size),
                    s.editor.font_size,
                    1.0,
                    FONT_SIZE_RANGE,
                    &["editor", "font_size"],
                    &theme,
                ),
                &theme,
            ),
            row(
                "Межстрочный интервал",
                None::<&str>,
                stepper(
                    "line-height",
                    format!("{:.1}", s.editor.line_height),
                    s.editor.line_height,
                    0.1,
                    LINE_HEIGHT_RANGE,
                    &["editor", "line_height"],
                    &theme,
                ),
                &theme,
            ),
            row(
                "Ширина табуляции",
                Some("Сколько пробелов вставляет Tab. Можно задать отдельно для языка."),
                int_stepper("tab-size", tab as usize, &["editor", "tab_size"], &theme),
                &theme,
            ),
        ]
    }

    fn render_languages(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = theme(cx).clone();
        let mut names: Vec<(String, Vec<String>, bool)> = LanguageRegistry::builtin()
            .languages()
            .map(|l| (l.name().to_owned(), l.config.path_suffixes.clone(), false))
            .collect();
        for language in crate::languages::registry(cx).languages() {
            if language.dir.is_some() {
                let entry = (
                    language.name().to_owned(),
                    language.config.path_suffixes.clone(),
                    true,
                );
                names.push(entry);
            }
        }

        let mut rows = vec![note(
            "Расширения файлов, отключение языка и свой размер табуляции. \
             Изменения применяются к файлам, открытым после них.",
            &theme,
        )];
        for (name, mut suffixes, user) in names {
            let language = s.language(&name);
            suffixes.extend(language.path_suffixes.iter().cloned());
            let suffixes = suffixes
                .iter()
                .map(|s| {
                    if s.contains('.') || s.starts_with(char::is_uppercase) {
                        s.clone()
                    } else {
                        format!(".{s}")
                    }
                })
                .collect::<Vec<_>>()
                .join("  ");
            let enabled_path = ["languages", name.as_str(), "enabled"];
            let tab_path = ["languages", name.as_str(), "tab_size"];
            let tab = s.tab_size(Some(&name));
            let title = if user {
                format!("{name} (своё)")
            } else {
                name.clone()
            };
            rows.push(row(
                title,
                Some(suffixes),
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_color(theme.text_muted)
                            .child("Tab")
                            .child(int_stepper(
                                SharedString::from(format!("tab-{name}")),
                                tab,
                                &tab_path,
                                &theme,
                            )),
                    )
                    .child(toggle(
                        SharedString::from(format!("enabled-{name}")),
                        language.enabled,
                        &enabled_path,
                        &theme,
                    )),
                &theme,
            ));
        }
        rows
    }

    fn render_extensions(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = theme(cx).clone();
        let dir = reicod_settings::extensions_dir();
        let mut rows = vec![note(
            "Свой язык — это папка с config.toml и, по желанию, highlights.scm. \
             Грамматики пока берутся из встроенных (rust, toml, json, python, javascript, \
             typescript, tsx), загрузка своих в WASM появится позже.",
            &theme,
        )];

        if let Some(dir) = dir.clone() {
            rows.push(row(
                "Папка языков",
                Some(dir.display().to_string()),
                button("open-dir", "Открыть папку", &theme).on_click(move |_, _, cx| {
                    let _ = std::fs::create_dir_all(&dir);
                    cx.open_with_system(&dir);
                }),
                &theme,
            ));
        }

        let registry = crate::languages::registry(cx);
        let user: Vec<_> = registry.languages().filter(|l| l.dir.is_some()).collect();
        if user.is_empty() {
            rows.push(note("Своих языков пока нет.", &theme));
        }
        for language in user {
            let dir = language.dir.clone().unwrap_or_default();
            rows.push(row(
                language.name().to_owned(),
                Some(format!(
                    "грамматика {} · {}",
                    language.config.grammar,
                    short(&dir)
                )),
                div(),
                &theme,
            ));
        }
        for error in settings::errors(cx) {
            rows.push(
                div()
                    .text_color(theme.error)
                    .child(error.clone())
                    .into_any_element(),
            );
        }
        rows.push(note(
            "Пример config.toml:\nname = \"RON\"\ngrammar = \"rust\"\npath_suffixes = [\"ron\"]\nline_comment = \"// \"",
            &theme,
        ));
        rows
    }

    fn render_ai(&self, s: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = theme(cx).clone();
        let mut rows = vec![note(
            "Подключённые модели и агенты. Ключи в файл не пишутся: укажи имя переменной \
             окружения (api_key_env). Модель, адрес и команду пока меняют в settings.toml. \
             Панель чата с агентом появится в 0.7.",
            &theme,
        )];

        if s.ai.agents.is_empty() {
            rows.push(note("Агентов пока нет — добавь ниже.", &theme));
        }
        let default =
            s.ai.default_agent
                .clone()
                .or_else(|| s.ai.agents.first().map(|a| a.name.clone()));
        for (ix, agent) in s.ai.agents.iter().enumerate() {
            let mut details = vec![agent.provider.label().to_owned()];
            details.extend(agent.model.clone());
            details.extend(agent.endpoint.clone());
            if let Some(command) = &agent.command {
                details.push(
                    std::iter::once(command.clone())
                        .chain(agent.args.clone())
                        .collect::<Vec<_>>()
                        .join(" "),
                );
            }
            let (key_text, key_color) = match Settings::agent_key_status(agent) {
                KeyStatus::NotNeeded => (None, theme.text_muted),
                KeyStatus::Found => (
                    Some(format!(
                        "ключ из {}",
                        agent.api_key_env.as_deref().unwrap_or_default()
                    )),
                    theme.text_accent,
                ),
                KeyStatus::Missing => (
                    Some(format!(
                        "переменная {} не задана",
                        agent.api_key_env.as_deref().unwrap_or_default()
                    )),
                    theme.error,
                ),
            };
            let is_default = default.as_deref() == Some(agent.name.as_str());
            let name = agent.name.clone();

            let controls = div()
                .flex()
                .items_center()
                .gap_2()
                .when_some(key_text, |el, text| {
                    el.child(div().text_xs().text_color(key_color).child(text))
                })
                .child(if is_default {
                    div()
                        .px_2()
                        .text_xs()
                        .text_color(theme.text_accent)
                        .child("основной")
                        .into_any_element()
                } else {
                    button(
                        SharedString::from(format!("default-{ix}")),
                        "Сделать основным",
                        &theme,
                    )
                    .on_click(move |_, _, cx| {
                        let name = name.clone();
                        settings::update(cx, |f| f.set(&["ai", "default_agent"], name.as_str()))
                    })
                    .into_any_element()
                })
                .child(
                    button(
                        SharedString::from(format!("remove-{ix}")),
                        "Удалить",
                        &theme,
                    )
                    .on_click(move |_, _, cx| settings::update(cx, |f| f.remove_agent(ix))),
                );
            rows.push(row(
                agent.name.clone(),
                Some(details.join(" · ")),
                controls,
                &theme,
            ));
        }

        let mut add = div().flex().flex_wrap().gap_2();
        for provider in Provider::ALL {
            add = add.child(
                button(
                    SharedString::from(format!("add-{}", provider.key())),
                    format!("+ {}", provider.label()),
                    &theme,
                )
                .on_click(move |_, _, cx| {
                    settings::update(cx, |f| f.push_agent(&provider.template()))
                }),
            );
        }
        rows.push(row("Добавить", None::<&str>, add, &theme));
        rows.push(
            link(
                "ai-edit",
                "Изменить модель, адрес или ключ в settings.toml",
                &theme,
            )
            .on_click(cx.listener(|this, _, _, cx| this.open_settings_file(cx)))
            .into_any_element(),
        );
        rows
    }

    fn font_row(
        &self,
        label: &'static str,
        target: FontTarget,
        current: &Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = theme(cx).clone();
        let shown = current.clone().unwrap_or_else(|| {
            let default = match target {
                FontTarget::Ui => Theme::dark().ui_font_family,
                FontTarget::Editor => Theme::dark().buffer_font_family,
            };
            format!("{default} (по умолчанию)")
        });
        let open = self.font_picker == Some(target);
        let picker_button = button(
            SharedString::from(format!("font-{label}")),
            format!("{shown}  ▾"),
            &theme,
        )
        .min_w(px(220.))
        .when_some(current.clone(), |el, family| el.font_family(family))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.font_picker = if this.font_picker == Some(target) {
                None
            } else {
                Some(target)
            };
            cx.notify();
        }));

        let mut column =
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(row(label, None::<&str>, picker_button, &theme));
        if open {
            column = column.child(self.render_font_list(target, current.clone(), cx));
        }
        column.into_any_element()
    }

    fn render_font_list(
        &self,
        target: FontTarget,
        current: Option<String>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx).clone();
        div()
            .h(px(280.))
            .flex()
            .flex_col()
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .bg(theme.panel_background)
            .child(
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
                                div()
                                    .id(ix)
                                    .h(px(28.))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_color(if selected {
                                        theme.text_accent
                                    } else {
                                        theme.text
                                    })
                                    .hover(|el| el.bg(theme.element_hover))
                                    .when_some(family.clone(), |el, f| el.font_family(f))
                                    .child(family.clone().unwrap_or_else(|| "По умолчанию".into()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.font_picker = None;
                                        let path = target.path();
                                        match &family {
                                            Some(f) => settings::update(cx, |file| {
                                                file.set(&path, f.as_ref())
                                            }),
                                            None => settings::update(cx, |file| file.remove(&path)),
                                        }
                                    }))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .track_scroll(&self.fonts_scroll),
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
        let rows = match self.section {
            Section::Appearance => self.render_appearance(&s, cx),
            Section::Editor => self.render_editor(&s, cx),
            Section::Languages => self.render_languages(&s, cx),
            Section::Extensions => self.render_extensions(cx),
            Section::Ai => self.render_ai(&s, cx),
        };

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
                    .flex()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .id("settings-content")
                            .flex_1()
                            .h_full()
                            .overflow_y_scroll()
                            .px_8()
                            .py_6()
                            .child(
                                div()
                                    .max_w(px(720.))
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    .child(div().text_xl().mb_2().child(self.section.title()))
                                    .children(rows),
                            ),
                    ),
            )
    }
}

fn short(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn row(
    title: impl Into<SharedString>,
    description: Option<impl Into<SharedString>>,
    control: impl IntoElement,
    theme: &Theme,
) -> AnyElement {
    div()
        .min_h(px(48.))
        .py_2()
        .flex()
        .items_center()
        .justify_between()
        .gap_6()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .min_w_0()
                .child(title.into())
                .when_some(description, |el, d| {
                    el.child(div().text_xs().text_color(theme.text_muted).child(d.into()))
                }),
        )
        .child(div().flex_none().child(control))
        .into_any_element()
}

fn note(text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .text_xs()
        .text_color(theme.text_muted)
        .whitespace_normal()
        .child(text.into())
        .into_any_element()
}

fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(ElementId::Name(id.into()))
        .h(px(28.))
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

fn link(id: &'static str, label: &'static str, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .py_1()
        .px_3()
        .text_xs()
        .text_color(theme.text_accent)
        .cursor_pointer()
        .hover(|el| el.underline())
        .child(label)
}

fn segmented(
    id: &'static str,
    options: &[(&'static str, &'static str)],
    current: &str,
    on_select: impl Fn(&'static str, &mut App) + Clone + 'static,
    theme: &Theme,
) -> impl IntoElement {
    let mut group = div()
        .flex()
        .p_0p5()
        .gap_0p5()
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .bg(theme.panel_background);
    for (label, value) in options.iter().copied() {
        let selected = value == current;
        let on_select = on_select.clone();
        group = group.child(
            div()
                .id(ElementId::Name(format!("{id}-{value}").into()))
                .h(px(26.))
                .px_3()
                .flex()
                .items_center()
                .rounded_sm()
                .cursor_pointer()
                .text_color(if selected {
                    theme.text
                } else {
                    theme.text_muted
                })
                .when(selected, |el| el.bg(theme.element_selected))
                .hover(|el| el.bg(theme.element_hover))
                .child(label)
                .on_click(move |_: &ClickEvent, _, cx| on_select(value, cx)),
        );
    }
    group
}

fn stepper(
    id: &'static str,
    shown: String,
    value: f32,
    step: f32,
    (min, max): (f32, f32),
    path: &'static [&'static str],
    theme: &Theme,
) -> impl IntoElement {
    let set = move |delta: f32| {
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let next = (((value + delta) * 10.).round() / 10.).clamp(min, max);
            settings::update(cx, |f| f.set(path, next as f64));
        }
    };
    let (dec, inc) = stepper_buttons(id, theme);
    stepper_frame(theme)
        .child(dec.on_click(set(-step)))
        .child(div().w(px(36.)).flex().justify_center().child(shown))
        .child(inc.on_click(set(step)))
}

fn int_stepper(
    id: impl Into<SharedString>,
    value: usize,
    path: &[&str],
    theme: &Theme,
) -> impl IntoElement {
    let id: SharedString = id.into();
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    let (min, max) = TAB_SIZE_RANGE;
    let set = move |next: usize| {
        let path = path.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            settings::update(cx, |f| f.set(&keys, next.clamp(min, max) as i64));
        }
    };
    let (dec, inc) = stepper_buttons(&id, theme);
    stepper_frame(theme)
        .child(dec.on_click(set(value.saturating_sub(1))))
        .child(
            div()
                .w(px(36.))
                .flex()
                .justify_center()
                .child(value.to_string()),
        )
        .child(inc.on_click(set(value + 1)))
}

fn stepper_frame(theme: &Theme) -> gpui::Div {
    div()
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
            .w(px(28.))
            .h(px(26.))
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

fn toggle(id: impl Into<SharedString>, on: bool, path: &[&str], theme: &Theme) -> impl IntoElement {
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    div()
        .id(ElementId::Name(id.into()))
        .w(px(36.))
        .h(px(20.))
        .p(px(2.))
        .flex()
        .when(on, |el| el.justify_end())
        .rounded_full()
        .cursor_pointer()
        .bg(if on {
            theme.text_accent
        } else {
            theme.element_selected
        })
        .child(div().size(px(16.)).rounded_full().bg(gpui::white()))
        .on_click(move |_, _, cx| {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            settings::update(cx, |f| f.set(&keys, !on));
        })
}
