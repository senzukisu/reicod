//! Bottom panel with terminal tabs (Ctrl+`).

use std::path::PathBuf;

use gpui::{
    div, prelude::*, px, App, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Window,
};
use reicod_ui::theme;

use crate::terminal_view::{TerminalView, TerminalViewEvent};

pub const DEFAULT_HEIGHT: f32 = 280.;

pub enum TerminalPanelEvent {
    /// The last terminal exited or was closed.
    Empty,
}

impl EventEmitter<TerminalPanelEvent> for TerminalPanel {}

pub struct TerminalPanel {
    focus_handle: FocusHandle,
    terminals: Vec<(Entity<TerminalView>, Subscription)>,
    active: usize,
}

impl TerminalPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            terminals: Vec::new(),
            active: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.terminals.is_empty()
    }

    pub fn add_terminal(
        &mut self,
        working_directory: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.new(|cx| TerminalView::new(working_directory, cx));
        let subscription =
            cx.subscribe_in(&view, window, |this, view, event, window, cx| match event {
                TerminalViewEvent::TitleChanged => cx.notify(),
                TerminalViewEvent::Exited => this.close(view.clone(), window, cx),
            });
        self.terminals.push((view, subscription));
        self.activate(self.terminals.len() - 1, window, cx);
    }

    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((view, _)) = self.terminals.get(ix) {
            self.active = ix;
            view.focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    pub fn close(
        &mut self,
        view: Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.terminals.iter().position(|(v, _)| *v == view) else {
            return;
        };
        let had_focus = self.focus_handle.contains_focused(window, cx);
        drop(self.terminals.remove(ix));
        if self.terminals.is_empty() {
            self.active = 0;
            cx.emit(TerminalPanelEvent::Empty);
        } else {
            self.active = self.active.min(self.terminals.len() - 1);
            if had_focus {
                self.activate(self.active, window, cx);
            }
        }
        cx.notify();
    }

    /// The active terminal, or the panel itself when empty.
    pub fn focus_target(&self, cx: &App) -> FocusHandle {
        match self.terminals.get(self.active) {
            Some((view, _)) => view.focus_handle(cx),
            None => self.focus_handle.clone(),
        }
    }

    pub fn contains_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle.contains_focused(window, cx)
    }
}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let tabs: Vec<_> = self
            .terminals
            .iter()
            .enumerate()
            .map(|(ix, (view, _))| {
                let active = ix == self.active;
                let title: SharedString = view.read(cx).title().unwrap_or_else(|| {
                    let n = ix + 1;
                    crate::tr!("Терминал {n}", "Terminal {n}", "Термінал {n}").into()
                });
                let close_view = view.clone();
                div()
                    .id(("terminal-tab", ix))
                    .h_full()
                    .max_w(px(220.))
                    .pl_3()
                    .pr_1()
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .border_r_1()
                    .border_color(theme.border)
                    .text_color(if active { theme.text } else { theme.text_muted })
                    .when(active, |el| el.bg(theme.editor_background))
                    .when(!active, |el| el.hover(|el| el.bg(theme.element_hover)))
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(title),
                    )
                    .child(
                        div()
                            .id(("terminal-close", ix))
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_sm()
                            .text_xs()
                            .hover(|el| el.bg(theme.element_selected))
                            .child(crate::assets::icon("close", 12., theme.text_muted))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.close(close_view.clone(), window, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.activate(ix, window, cx)))
            })
            .collect();

        let content = self
            .terminals
            .get(self.active)
            .map(|(view, _)| view.clone());

        div()
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.editor_background)
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .h(px(30.))
                    .flex_none()
                    .flex()
                    .bg(theme.panel_background)
                    .border_b_1()
                    .border_color(theme.border)
                    .text_size(px(theme.ui_font_size))
                    .children(tabs)
                    .child(
                        div()
                            .id("terminal-new")
                            .px_3()
                            .h_full()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_color(theme.text_muted)
                            .hover(|el| el.bg(theme.element_hover).text_color(theme.text))
                            .child("+")
                            .on_click(cx.listener(|_, _, window, cx| {
                                window.dispatch_action(Box::new(crate::workspace::NewTerminal), cx)
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().children(content))
    }
}
