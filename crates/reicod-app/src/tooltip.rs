//! A small label that appears when hovering a button.

use gpui::{div, prelude::*, AnyView, App, Context, SharedString, Window};
use reicod_ui::theme;

pub struct Tooltip {
    text: SharedString,
    keys: Option<SharedString>,
}

impl Tooltip {
    /// For `.tooltip(...)`: the text, and the shortcut if it has one.
    pub fn text(
        text: impl Into<SharedString>,
        keys: Option<String>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        let keys: Option<SharedString> = keys.map(Into::into);
        move |_, cx| {
            cx.new(|_| Tooltip {
                text: text.clone(),
                keys: keys.clone(),
            })
            .into()
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.panel_background)
            .shadow_md()
            .text_xs()
            .text_color(theme.text)
            .flex()
            .gap_2()
            .child(self.text.clone())
            .children(
                self.keys
                    .clone()
                    .map(|k| div().text_color(theme.text_muted).child(k)),
            )
    }
}
