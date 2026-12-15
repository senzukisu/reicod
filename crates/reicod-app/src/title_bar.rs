//! Custom title bar: app menu, project, branch, window buttons.
//!
//! On Windows the drag area and buttons are marked with `window_control_area`,
//! so the OS treats them as a real caption (snap layouts, double-click to maximize).

use std::sync::OnceLock;

use gpui::{
    actions, anchored, deferred, div, point, prelude::*, px, Action, Anchor, AnchoredPositionMode,
    App, Context, KeyContext, MouseButton, SharedString, Window, WindowControlArea,
};
use reicod_ui::theme;

use crate::{editor_view as editor, workspace as ws, Quit};

actions!(title_bar, [CloseMenu]);

pub const HEIGHT: f32 = 34.;

enum Entry {
    Item(&'static str, Box<dyn Action>),
    Separator,
}

struct Menu {
    name: &'static str,
    entries: Vec<Entry>,
}

fn menus() -> Vec<Menu> {
    use Entry::{Item, Separator};
    vec![
        Menu {
            name: "ReiCod",
            entries: vec![
                Item("Настройки", Box::new(ws::OpenSettings)),
                Item("Открыть settings.toml", Box::new(ws::OpenSettingsFile)),
                Separator,
                Item("Выход", Box::new(Quit)),
            ],
        },
        Menu {
            name: "Файл",
            entries: vec![
                Item("Открыть папку…", Box::new(ws::OpenFolder)),
                Separator,
                Item("Сохранить", Box::new(editor::Save)),
            ],
        },
        Menu {
            name: "Правка",
            entries: vec![
                Item("Отменить", Box::new(editor::Undo)),
                Item("Повторить", Box::new(editor::Redo)),
                Separator,
                Item("Вырезать", Box::new(editor::Cut)),
                Item("Копировать", Box::new(editor::Copy)),
                Item("Вставить", Box::new(editor::Paste)),
                Separator,
                Item("Выделить всё", Box::new(editor::SelectAll)),
            ],
        },
        Menu {
            name: "Вид",
            entries: vec![
                Item("Дерево файлов", Box::new(ws::FocusFileTree)),
                Item("Обновить дерево", Box::new(ws::RefreshFileTree)),
                Separator,
                Item("Сменить тему", Box::new(ws::ToggleTheme)),
            ],
        },
    ]
}

pub struct TitleBar {
    project: Option<SharedString>,
    branch: Option<SharedString>,
    open_menu: Option<usize>,
}

impl TitleBar {
    pub fn new() -> Self {
        Self {
            project: None,
            branch: None,
            open_menu: None,
        }
    }

    pub fn set_project(
        &mut self,
        project: Option<SharedString>,
        branch: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if self.project != project || self.branch != branch {
            self.project = project;
            self.branch = branch;
            cx.notify();
        }
    }

    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.open_menu.take().is_some() {
            cx.notify();
        }
    }

    fn render_menu_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(open) = self.open_menu else {
            let glyph = if cfg!(windows) { "\u{E700}" } else { "☰" };
            return div().child(
                button("app-menu", cx)
                    .font_family(icon_font(cx))
                    .text_size(px(12.))
                    .child(glyph)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_menu = Some(0);
                        cx.notify();
                    })),
            );
        };

        let theme = theme(cx).clone();
        let mut row = div().flex().items_center();
        for (ix, menu) in menus().into_iter().enumerate() {
            let is_open = ix == open;
            let mut item = button(format!("menu-{ix}"), cx)
                .child(menu.name)
                .when(is_open, |b| {
                    b.bg(theme.element_selected).text_color(theme.text)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_menu = (this.open_menu != Some(ix)).then_some(ix);
                    cx.notify();
                }))
                // hovering another menu while one is open switches to it
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered && this.open_menu.is_some_and(|open| open != ix) {
                        this.open_menu = Some(ix);
                        cx.notify();
                    }
                }));
            if is_open {
                item = item.child(self.render_dropdown(menu, cx));
            }
            row = row.child(item);
        }
        row
    }

    fn render_dropdown(&self, menu: Menu, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        // Show editor shortcuts even when focus is in the file tree.
        let mut key_context = KeyContext::default();
        key_context.add(ws::KEY_CONTEXT);
        key_context.add(editor::KEY_CONTEXT);

        let mut list = div()
            .id("menu-dropdown")
            .occlude()
            .min_w(px(240.))
            .py_1()
            .flex()
            .flex_col()
            .bg(theme.panel_background)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_lg();

        for (ix, entry) in menu.entries.into_iter().enumerate() {
            list = match entry {
                Entry::Separator => list.child(div().my_1().h(px(1.)).bg(theme.border)),
                Entry::Item(label, action) => list.child(
                    div()
                        .id(ix)
                        .h(px(26.))
                        .mx_1()
                        .px_3()
                        .rounded_sm()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_6()
                        .text_color(theme.text)
                        .hover(|el| el.bg(theme.element_hover))
                        .child(label)
                        .child(Shortcut {
                            action: action.boxed_clone(),
                            context: key_context.clone(),
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.close_menu(cx);
                            window.dispatch_action(action.boxed_clone(), cx);
                        })),
                ),
            };
        }

        deferred(
            anchored()
                .anchor(Anchor::TopLeft)
                .offset(point(px(0.), px(HEIGHT - 6.)))
                .snap_to_window_with_margin(px(8.))
                .child(list),
        )
        .with_priority(2)
    }

    /// Invisible layer below the title bar that closes the menu on an outside click.
    fn render_overlay(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        deferred(
            anchored()
                .position_mode(AnchoredPositionMode::Window)
                .position(point(px(0.), px(HEIGHT)))
                .child(
                    div()
                        .id("menu-overlay")
                        .occlude()
                        .w(size.width)
                        .h(size.height - px(HEIGHT))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.close_menu(cx)),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, _, _, cx| this.close_menu(cx)),
                        ),
                ),
        )
        .with_priority(1)
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        // leave room for the traffic lights on macOS
        let left = if cfg!(target_os = "macos") { 80. } else { 6. };

        div()
            .id("title-bar")
            .h(px(HEIGHT))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .pl(px(left))
            .bg(theme.title_bar_background)
            .border_b_1()
            .border_color(theme.border)
            .child(self.render_menu_bar(cx))
            .when_some(self.project.clone(), |bar, project| {
                bar.child(
                    button("project", cx)
                        .ml_1()
                        .text_color(theme.text)
                        .child(project)
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(ws::OpenFolder), cx)
                        }),
                )
            })
            .when_some(self.branch.clone(), |bar, branch| {
                bar.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_1()
                        .text_color(theme.text_muted)
                        .child("⎇")
                        .child(branch),
                )
            })
            .child(
                div()
                    .id("drag-area")
                    .h_full()
                    .flex_1()
                    .window_control_area(WindowControlArea::Drag)
                    .when(cfg!(target_os = "linux"), |el| {
                        el.on_mouse_down(MouseButton::Left, |_, window, _| {
                            window.start_window_move()
                        })
                    }),
            )
            .when(!cfg!(target_os = "macos"), |bar| {
                bar.child(window_buttons(window, cx))
            })
            .when(self.open_menu.is_some(), |bar| {
                bar.child(self.render_overlay(window, cx))
            })
    }
}

fn button(id: impl Into<SharedString>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let theme = theme(cx);
    div()
        .id(gpui::ElementId::Name(id.into()))
        .h(px(24.))
        .px_2()
        .flex()
        .items_center()
        .rounded_md()
        .text_color(theme.text_muted)
        .cursor_pointer()
        .hover(|el| el.bg(theme.element_hover).text_color(theme.text))
}

/// Keybinding text for a menu item, looked up in the keymap at render time.
#[derive(IntoElement)]
struct Shortcut {
    action: Box<dyn Action>,
    context: KeyContext,
}

impl RenderOnce for Shortcut {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let os = cx.platform_info().os;
        let text = window
            .bindings_for_action_in_context(self.action.as_ref(), self.context)
            .last()
            .map(|binding| {
                binding
                    .keystrokes()
                    .iter()
                    .map(|k| k.display(os).to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        div().text_xs().text_color(theme(cx).text_muted).child(text)
    }
}

/// Segoe Fluent Icons ships with Windows 11 only; Windows 10 has MDL2 with the same codepoints.
pub fn icon_font(cx: &App) -> &'static str {
    static FONT: OnceLock<&'static str> = OnceLock::new();
    FONT.get_or_init(|| {
        if !cfg!(windows) {
            return "";
        }
        let fluent = cx
            .text_system()
            .all_font_names()
            .iter()
            .any(|name| name == "Segoe Fluent Icons");
        if fluent {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        }
    })
}

pub fn window_buttons(window: &mut Window, cx: &App) -> impl IntoElement {
    let theme = theme(cx);
    let font = icon_font(cx);

    let button = |id: &'static str, glyph: &'static str, area: WindowControlArea| {
        let close = matches!(area, WindowControlArea::Close);
        div()
            .id(id)
            .h_full()
            .w(px(46.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .text_color(theme.text_muted)
            .when(!font.is_empty(), |el| el.font_family(font))
            .hover(move |el| {
                if close {
                    el.bg(gpui::rgb(0xc42b1c)).text_color(gpui::white())
                } else {
                    el.bg(theme.element_hover).text_color(theme.text)
                }
            })
            .window_control_area(area)
            // no native hit-testing on Linux
            .when(cfg!(target_os = "linux"), move |el| {
                el.on_click(move |_, window, _| match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    WindowControlArea::Close => window.remove_window(),
                    WindowControlArea::Drag => {}
                })
            })
            .child(glyph)
    };

    let (min, max, restore, close) = if cfg!(windows) {
        ("\u{E921}", "\u{E922}", "\u{E923}", "\u{E8BB}")
    } else {
        ("—", "☐", "❐", "✕")
    };

    div()
        .h_full()
        .flex()
        .child(button("minimize", min, WindowControlArea::Min))
        .child(if window.is_maximized() {
            button("restore", restore, WindowControlArea::Max)
        } else {
            button("maximize", max, WindowControlArea::Max)
        })
        .child(button("close", close, WindowControlArea::Close))
}
