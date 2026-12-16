//! Built-in dark and light themes, stored as a GPUI global.

use gpui::{rgb, App, Global, Hsla, SharedString};

#[derive(Debug, Clone)]
pub struct Theme {
    pub name: SharedString,
    pub is_dark: bool,

    pub background: Hsla,
    pub panel_background: Hsla,
    pub editor_background: Hsla,
    pub border: Hsla,
    pub status_bar_background: Hsla,
    pub title_bar_background: Hsla,

    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_accent: Hsla,
    pub error: Hsla,

    pub element_hover: Hsla,
    pub element_selected: Hsla,

    pub cursor: Hsla,
    pub selection: Hsla,
    pub active_line: Hsla,
    /// Find results; the current one is drawn on top with the selection color.
    pub search_match: Hsla,
    pub line_number: Hsla,
    pub line_number_active: Hsla,
    /// Git gutter: added, changed and deleted lines.
    pub git_added: Hsla,
    pub git_modified: Hsla,
    pub git_deleted: Hsla,

    /// Highlight name -> color, see `reicod_syntax::HIGHLIGHT_NAMES`.
    pub syntax: Vec<(&'static str, Hsla)>,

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

/// Bundled with the app (see `reicod-app/src/fonts.rs`), so it's the same everywhere.
fn default_buffer_font() -> &'static str {
    "JetBrains Mono"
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
            error: c(0xe06c75),
            element_hover: c(0x2a2d36),
            element_selected: c(0x323745),
            cursor: c(0x74ade8),
            selection: Hsla {
                a: 0.28,
                ..c(0x74ade8)
            },
            active_line: c(0x22252d),
            search_match: Hsla {
                a: 0.30,
                ..c(0xe5c07b)
            },
            line_number: c(0x4e5463),
            line_number_active: c(0xa9afbc),
            git_added: c(0x6a9955),
            git_modified: c(0x4d8fd6),
            git_deleted: c(0xd16969),
            syntax: vec![
                ("attribute", c(0x74ade8)),
                ("boolean", c(0xd19a66)),
                ("comment", c(0x6b727f)),
                ("constant", c(0xd19a66)),
                ("constructor", c(0x6eb4bf)),
                ("escape", c(0x56b6c2)),
                ("function", c(0x73ade9)),
                ("function.macro", c(0x6eb4bf)),
                ("keyword", c(0xb477cf)),
                ("label", c(0x74ade8)),
                ("link", c(0x74ade8)),
                ("title", c(0xd07277)),
                ("module", c(0xdcdfe4)),
                ("number", c(0xd19a66)),
                ("operator", c(0x6eb4bf)),
                ("property", c(0xd07277)),
                ("punctuation", c(0xacb2be)),
                ("string", c(0xa1c181)),
                ("string.special", c(0xd19a66)),
                ("tag", c(0xd07277)),
                ("type", c(0x6eb4bf)),
                ("variable.builtin", c(0xd07277)),
                ("variable.parameter", c(0xdcdfe4)),
            ],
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
            error: c(0xcf222e),
            element_hover: c(0xe8e8eb),
            element_selected: c(0xdcdde3),
            cursor: c(0x0969da),
            selection: Hsla {
                a: 0.22,
                ..c(0x0969da)
            },
            active_line: c(0xf0f0f2),
            search_match: Hsla {
                a: 0.40,
                ..c(0xf2cc60)
            },
            line_number: c(0xb0b5bd),
            line_number_active: c(0x57606a),
            git_added: c(0x2da44e),
            git_modified: c(0x0969da),
            git_deleted: c(0xcf222e),
            syntax: vec![
                ("attribute", c(0x0550ae)),
                ("boolean", c(0x0550ae)),
                ("comment", c(0x6e7781)),
                ("constant", c(0x0550ae)),
                ("constructor", c(0x953800)),
                ("escape", c(0x0a3069)),
                ("function", c(0x8250df)),
                ("function.macro", c(0x0550ae)),
                ("keyword", c(0xcf222e)),
                ("label", c(0x0550ae)),
                ("link", c(0x0969da)),
                ("title", c(0x0550ae)),
                ("number", c(0x0550ae)),
                ("operator", c(0xcf222e)),
                ("property", c(0x0550ae)),
                ("punctuation", c(0x57606a)),
                ("string", c(0x0a3069)),
                ("string.special", c(0x0550ae)),
                ("tag", c(0x116329)),
                ("type", c(0x953800)),
                ("variable.builtin", c(0x0550ae)),
            ],
            ui_font_family: default_ui_font().into(),
            ui_font_size: 13.0,
            buffer_font_family: default_buffer_font().into(),
            buffer_font_size: 14.0,
            buffer_line_height: 1.5,
        }
    }

    /// Color for a highlight name, falling back to its parent (`function.method` -> `function`).
    pub fn syntax_color(&self, mut name: &str) -> Option<Hsla> {
        loop {
            if let Some((_, color)) = self.syntax.iter().find(|(n, _)| *n == name) {
                return Some(*color);
            }
            name = &name[..name.rfind('.')?];
        }
    }
}

pub fn theme(cx: &App) -> &Theme {
    cx.global::<Theme>()
}
