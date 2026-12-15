//! Тема оформления. Пока две встроенные (тёмная и светлая); загрузка из TOML — на этапе 6.
//!
//! Тема хранится как *global* в GPUI: одно значение на всё приложение, доступное из
//! любого контекста через `cx.global::<Theme>()`. При смене темы достаточно заменить
//! global и перерисовать окна.

use gpui::{rgb, App, Global, Hsla, SharedString};

#[derive(Debug, Clone)]
pub struct Theme {
    pub name: SharedString,
    pub is_dark: bool,

    // Поверхности
    pub background: Hsla,
    pub panel_background: Hsla,
    pub editor_background: Hsla,
    pub border: Hsla,
    pub status_bar_background: Hsla,
    pub title_bar_background: Hsla,

    // Текст
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_accent: Hsla,

    // Элементы списков (дерево файлов)
    pub element_hover: Hsla,
    pub element_selected: Hsla,

    // Редактор
    pub cursor: Hsla,
    pub selection: Hsla,
    pub active_line: Hsla,
    pub line_number: Hsla,
    pub line_number_active: Hsla,

    // Шрифты
    pub ui_font_family: SharedString,
    pub ui_font_size: f32,
    pub buffer_font_family: SharedString,
    pub buffer_font_size: f32,
    pub buffer_line_height: f32,
}

impl Global for Theme {}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Моноширинный шрифт по умолчанию для платформы. Если его нет в системе,
/// GPUI подставит запасной шрифт.
fn default_buffer_font() -> &'static str {
    if cfg!(target_os = "windows") {
        "Consolas"
    } else if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        "DejaVu Sans Mono"
    }
}

fn default_ui_font() -> &'static str {
    if cfg!(target_os = "windows") {
        "Segoe UI"
    } else if cfg!(target_os = "macos") {
        ".SystemUIFont"
    } else {
        "Ubuntu"
    }
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            name: "ReiCod Dark".into(),
            is_dark: true,
            background: c(0x1b1d23),
            panel_background: c(0x1f2128),
            editor_background: c(0x1b1d23),
            border: c(0x2c2f38),
            status_bar_background: c(0x1f2128),
            title_bar_background: c(0x17191e),
            text: c(0xdcdfe4),
            text_muted: c(0x8b919e),
            text_accent: c(0x74ade8),
            element_hover: c(0x2a2d36),
            element_selected: c(0x323745),
            cursor: c(0x74ade8),
            selection: Hsla {
                a: 0.28,
                ..c(0x74ade8)
            },
            active_line: c(0x22252d),
            line_number: c(0x4e5463),
            line_number_active: c(0xa9afbc),
            ui_font_family: default_ui_font().into(),
            ui_font_size: 13.0,
            buffer_font_family: default_buffer_font().into(),
            buffer_font_size: 14.0,
            buffer_line_height: 1.5,
        }
    }

    pub fn light() -> Self {
        Self {
            name: "ReiCod Light".into(),
            is_dark: false,
            background: c(0xfafafa),
            panel_background: c(0xf2f2f3),
            editor_background: c(0xfafafa),
            border: c(0xe2e2e5),
            status_bar_background: c(0xf2f2f3),
            title_bar_background: c(0xebebee),
            text: c(0x24292f),
            text_muted: c(0x6e7781),
            text_accent: c(0x0969da),
            element_hover: c(0xe8e8eb),
            element_selected: c(0xdcdde3),
            cursor: c(0x0969da),
            selection: Hsla {
                a: 0.22,
                ..c(0x0969da)
            },
            active_line: c(0xf0f0f2),
            line_number: c(0xb0b5bd),
            line_number_active: c(0x57606a),
            ui_font_family: default_ui_font().into(),
            ui_font_size: 13.0,
            buffer_font_family: default_buffer_font().into(),
            buffer_font_size: 14.0,
            buffer_line_height: 1.5,
        }
    }

    pub fn init(cx: &mut App) {
        cx.set_global(Theme::dark());
    }

    pub fn toggle(cx: &mut App) {
        let next = if cx.global::<Theme>().is_dark {
            Theme::light()
        } else {
            Theme::dark()
        };
        cx.set_global(next);
        cx.refresh_windows();
    }
}

/// Удобный доступ к теме: `theme(cx).text`.
pub fn theme(cx: &App) -> &Theme {
    cx.global::<Theme>()
}
