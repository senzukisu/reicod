//! Building blocks of the settings pages: rows, buttons, dropdowns, switches.

use super::*;

impl SettingsWindow {
    pub(super) fn dropdown(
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

    pub(super) fn font_dropdown(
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

        // the default comes first, unless the list is being searched
        let filter = self.font_filter.read(cx).text().trim().to_lowercase();
        let fonts: Vec<Option<SharedString>> = filter
            .is_empty()
            .then_some(None)
            .into_iter()
            .chain(
                self.fonts
                    .iter()
                    .filter(|font| font.to_lowercase().contains(&filter))
                    .cloned()
                    .map(Some),
            )
            .collect();
        let field = div()
            .h(px(30.))
            .mx_1()
            .mb_1()
            .px_2()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .child(icon("search", 12., theme.text_muted))
            .child(div().flex_1().h(px(20.)).child(self.font_filter.clone()));
        let nothing = fonts.is_empty().then(|| {
            div()
                .px_4()
                .py_2()
                .text_color(theme.text_muted)
                .child(t("Ничего не найдено", "No matches"))
        });

        let list = popover(id, &theme, cx)
            .w(px(280.))
            .h(px(320.))
            .child(field)
            .children(nothing)
            .child(
                uniform_list(
                    "fonts",
                    fonts.len(),
                    cx.processor(move |_, range: Range<usize>, _, cx| {
                        let theme = reicod_ui::theme(cx).clone();
                        range
                            .map(|ix| {
                                let family = fonts[ix].clone();
                                let selected = family.as_deref() == current.as_deref();
                                let label = family
                                    .clone()
                                    .unwrap_or_else(|| t("По умолчанию", "Default").into());
                                // every font is shown in itself
                                let row = option_row(ix.into(), label, selected, &theme)
                                    .when_some(family.clone(), |el, font| el.font_family(font));
                                row.on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_dropdown = None;
                                    let path = target.path();
                                    match &family {
                                        Some(f) => {
                                            settings::update(cx, |file| file.set(&path, f.as_ref()))
                                        }
                                        None => settings::update(cx, |file| file.remove(&path)),
                                    }
                                }))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .track_scroll(&self.fonts_scroll),
            );
        self.with_popover(id, dropdown_button(id, label, preview, &theme), list, cx)
    }

    pub(super) fn with_popover(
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
            .child(button.on_click(cx.listener(move |this, _, window, cx| {
                if this.open_dropdown.take().is_none() {
                    this.open_dropdown = Some(id);
                    this.font_filter.update(cx, |input, cx| input.clear(cx));
                    if FONT_DROPDOWNS.contains(&id) {
                        this.fonts_scroll.scroll_to_item(0, ScrollStrategy::Top);
                        this.font_filter.focus_handle(cx).focus(window, cx);
                    }
                }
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
}

pub(super) fn render_section(
    title: impl IntoElement,
    rows: Vec<Row>,
    changes: &Changes,
    theme: &Theme,
) -> AnyElement {
    let header = div()
        .pb_2()
        .border_b_1()
        .border_color(theme.border)
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(title);
    let mut section = div().pt_6().flex().flex_col().child(header);
    for row in rows {
        let changed = row.is_changed(changes);
        let text = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w_0()
            .child(row.title)
            .when_some(row.description, |el, d| {
                el.child(div().text_xs().text_color(theme.text_muted).child(d))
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
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(changed, |el| el.child(reset_button(row.keys, theme)))
                        .child(row.control),
                ),
        );
    }
    section.into_any_element()
}

/// Shown next to a changed setting: takes it out of settings.toml.
fn reset_button(keys: Vec<Vec<String>>, theme: &Theme) -> impl IntoElement {
    let id = keys.first().map(|key| key.join(".")).unwrap_or_default();
    div()
        .id(ElementId::Name(format!("reset-{id}").into()))
        .size(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .hover(|el| el.bg(theme.element_hover))
        .child(icon("undo", 13., theme.text_accent))
        .tooltip(crate::tooltip::Tooltip::text(
            t("Вернуть по умолчанию", "Reset to default"),
            None,
        ))
        .on_click(move |_, _, cx| {
            settings::update(cx, |file| {
                for key in &keys {
                    let key: Vec<&str> = key.iter().map(String::as_str).collect();
                    file.remove(&key);
                }
            })
        })
}

pub(super) fn kbd_owned(keys: String, theme: &Theme) -> impl IntoElement {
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
pub(super) fn available_shells() -> Vec<(String, &'static str)> {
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

pub(super) fn button(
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

pub(super) fn dropdown_button(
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
        .gap_2()
        .child(text)
        .child(crate::assets::icon("chevron-down", 12., theme.text_muted))
}

pub(super) fn popover(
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

pub(super) fn option_row(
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

pub(super) fn float_stepper(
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

pub(super) fn int_stepper(
    id: SharedString,
    value: usize,
    path: &[&str],
    cx: &App,
) -> impl IntoElement {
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

pub(super) fn path(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

/// ".rs  .rs.in  Cargo.lock"
pub(super) fn files_label(suffixes: &[String]) -> String {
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
pub(super) fn stepper(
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

pub(super) fn stepper_frame(theme: &Theme) -> gpui::Div {
    div()
        .h(px(30.))
        .flex()
        .items_center()
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .bg(theme.panel_background)
}

pub(super) fn stepper_buttons(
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
pub(super) fn toggle(id: SharedString, on: bool, path: Vec<String>, cx: &App) -> impl IntoElement {
    let clicked = id.clone();
    switch(id, on, cx).on_click(move |_, _, cx| {
        crate::anim::mark_toggled(&clicked);
        let keys: Vec<&str> = path.iter().map(String::as_str).collect();
        settings::update(cx, |f| f.set(&keys, !on));
    })
}

/// The switch itself; the caller decides what a click does.
pub(super) fn switch(id: SharedString, on: bool, cx: &App) -> gpui::Stateful<gpui::Div> {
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
