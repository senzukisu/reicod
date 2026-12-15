//! Собственный заголовок окна вместо системного (как в Zed).
//!
//! Окно создаётся с `TitlebarOptions { appears_transparent: true }`: система перестаёт
//! рисовать свой заголовок, и мы рисуем его сами в цветах темы.
//!
//! Перетаскивание и кнопки работают через `window_control_area`: мы лишь помечаем
//! области («здесь можно тащить окно», «это кнопка закрытия»), а на Windows GPUI
//! отвечает системе на `WM_NCHITTEST` так, будто это настоящий заголовок. Поэтому
//! бесплатно работают двойной клик (развернуть), Aero Snap и меню Snap Layouts
//! при наведении на кнопку «развернуть» в Windows 11.
//! На macOS остаются системные «светофоры» — для них только оставляем отступ слева.

use std::sync::OnceLock;

use gpui::{div, prelude::*, px, App, MouseButton, SharedString, Window, WindowControlArea};
use reicod_ui::theme;

pub const TITLE_BAR_HEIGHT: f32 = 32.;

pub fn render_title_bar(title: SharedString, window: &mut Window, cx: &App) -> impl IntoElement {
    let theme = theme(cx);
    let left_padding = if cfg!(target_os = "macos") {
        px(80.)
    } else {
        px(12.)
    };

    let mut bar = div()
        .id("title-bar")
        .h(px(TITLE_BAR_HEIGHT))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .bg(theme.title_bar_background)
        .border_b_1()
        .border_color(theme.border)
        .child(
            // Вся свободная часть заголовка — область перетаскивания окна.
            div()
                .id("title-bar-drag")
                .h_full()
                .flex_1()
                .flex()
                .items_center()
                .pl(left_padding)
                .gap_2()
                .window_control_area(WindowControlArea::Drag)
                .child(div().text_color(theme.text_accent).child("◆"))
                .child(div().text_color(theme.text_muted).text_xs().child(title))
                // Linux (X11/Wayland с клиентскими декорациями): двигаем окно сами.
                .when(cfg!(target_os = "linux"), |el| {
                    el.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                }),
        );

    if !cfg!(target_os = "macos") {
        bar = bar.child(window_controls(window, cx));
    }
    bar
}

/// Шрифт со значками кнопок окна. Segoe Fluent Icons есть только в Windows 11,
/// в Windows 10 — Segoe MDL2 Assets (коды значков совпадают). Проверяем один раз.
fn icon_font(cx: &App) -> &'static str {
    static FONT: OnceLock<&'static str> = OnceLock::new();
    FONT.get_or_init(|| {
        if !cfg!(target_os = "windows") {
            return "";
        }
        let names = cx.text_system().all_font_names();
        if names.iter().any(|n| n == "Segoe Fluent Icons") {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        }
    })
}

/// Кнопки «свернуть / развернуть / закрыть». Значки — из системного шрифта
/// Segoe Fluent Icons (Windows 11) / Segoe MDL2 Assets (Windows 10), как у
/// стандартных окон Windows.
fn window_controls(window: &mut Window, cx: &App) -> impl IntoElement {
    let theme = theme(cx);
    let maximized = window.is_maximized();
    let icon_font = icon_font(cx);

    let button = |id: &'static str,
                  glyph: &'static str,
                  fallback: &'static str,
                  area: WindowControlArea,
                  close: bool| {
        let label = if cfg!(target_os = "windows") {
            glyph
        } else {
            fallback
        };
        div()
            .id(id)
            .h_full()
            .w(px(46.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .text_color(theme.text_muted)
            .when(!icon_font.is_empty(), |el| el.font_family(icon_font))
            .hover(move |el| {
                if close {
                    el.bg(gpui::rgb(0xc42b1c)).text_color(gpui::white())
                } else {
                    el.bg(theme.element_hover).text_color(theme.text)
                }
            })
            .window_control_area(area)
            // На Linux системного hit-test нет — нажатия обрабатываем сами.
            .when(cfg!(target_os = "linux"), move |el| {
                el.on_click(move |_, window, _| match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Max => window.zoom_window(),
                    WindowControlArea::Close => window.remove_window(),
                    WindowControlArea::Drag => {}
                })
            })
            .child(label)
    };

    div()
        .h_full()
        .flex()
        .child(button(
            "minimize",
            "\u{E921}",
            "—",
            WindowControlArea::Min,
            false,
        ))
        .child(if maximized {
            button("restore", "\u{E923}", "❐", WindowControlArea::Max, false)
        } else {
            button("maximize", "\u{E922}", "☐", WindowControlArea::Max, false)
        })
        .child(button(
            "close",
            "\u{E8BB}",
            "✕",
            WindowControlArea::Close,
            true,
        ))
}
