//! A pane: a row of tabs and the active editor. Splits are made of panes.

use crate::assets::icon;
use crate::i18n::t;
use crate::snow::Snow;
use std::collections::HashMap;
use std::path::Path;

use gpui::{
    actions, div, prelude::*, px, Action, App, Context, Entity, EntityId, EventEmitter,
    FocusHandle, Focusable, PromptLevel, SharedString, Subscription, Task, Window,
};
use reicod_ui::theme;
use reicod_workspace::pane_group::SplitAxis;

use crate::editor_view::{EditorEvent, EditorView};

actions!(
    pane,
    [
        CloseActiveItem,
        ActivateNextItem,
        ActivatePrevItem,
        SplitRight,
        SplitDown
    ]
);

pub const KEY_CONTEXT: &str = "Pane";

pub enum PaneEvent {
    Focused,
    Split(SplitAxis),
    /// The last tab was closed or moved away.
    Empty,
    Editor(EditorEvent),
}

impl EventEmitter<PaneEvent> for Pane {}

pub struct Pane {
    focus_handle: FocusHandle,
    items: Vec<Entity<EditorView>>,
    active: usize,
    /// The pane that opened files go to.
    current: bool,
    /// Falls while no file is open, in season.
    snow: Option<Entity<Snow>>,
    item_subscriptions: HashMap<EntityId, Vec<Subscription>>,
    _focus_subscription: Subscription,
}

/// What travels with a dragged tab.
#[derive(Clone)]
pub struct DraggedTab {
    pane: Entity<Pane>,
    item: Entity<EditorView>,
    title: SharedString,
}

struct DraggedTabView(SharedString);

impl Render for DraggedTabView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(theme.element_selected)
            .border_1()
            .border_color(theme.border)
            .text_color(theme.text)
            .font_family(theme.ui_font_family.clone())
            .text_size(px(theme.ui_font_size))
            .child(self.0.clone())
    }
}

impl Pane {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let focus_subscription = cx.on_focus_in(&focus_handle, window, |_, _, cx| {
            cx.emit(PaneEvent::Focused)
        });
        Self {
            focus_handle,
            items: Vec::new(),
            active: 0,
            current: true,
            snow: None,
            item_subscriptions: HashMap::new(),
            _focus_subscription: focus_subscription,
        }
    }

    pub fn items(&self) -> &[Entity<EditorView>] {
        &self.items
    }

    pub fn active_item(&self) -> Option<&Entity<EditorView>> {
        self.items.get(self.active)
    }

    pub fn item_for_path(&self, path: &Path, cx: &App) -> Option<usize> {
        self.items
            .iter()
            .position(|item| item.read(cx).path().as_deref() == Some(path))
    }

    pub fn add_item(
        &mut self,
        item: Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_item(self.items.len(), item, window, cx);
    }

    fn insert_item(
        &mut self,
        ix: usize,
        item: Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscriptions = vec![
            cx.observe(&item, |_, _, cx| cx.notify()),
            cx.subscribe(&item, |_, _, event: &EditorEvent, cx| {
                cx.emit(PaneEvent::Editor(event.clone()))
            }),
        ];
        self.item_subscriptions
            .insert(item.entity_id(), subscriptions);
        let ix = ix.min(self.items.len());
        self.items.insert(ix, item);
        self.activate(ix, window, cx);
    }

    pub fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.items.get(ix) {
            self.active = ix;
            item.focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    /// The active editor, or the pane itself when it has no tabs.
    pub fn focus_target(&self, cx: &App) -> FocusHandle {
        match self.active_item() {
            Some(item) => item.focus_handle(cx),
            None => self.focus_handle.clone(),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_target(cx).focus(window, cx);
    }

    /// Removes a tab without asking anything (it was moved or already confirmed).
    pub fn take_item(
        &mut self,
        item: &Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.items.iter().position(|i| i == item) else {
            return;
        };
        self.items.remove(ix);
        self.item_subscriptions.remove(&item.entity_id());
        if self.items.is_empty() {
            self.active = 0;
            cx.emit(PaneEvent::Empty);
        } else {
            if self.active > ix || self.active == self.items.len() {
                self.active = self.active.saturating_sub(1);
            }
            if self.focus_handle.contains_focused(window, cx) || window.focused(cx).is_none() {
                self.focus(window, cx);
            }
        }
        cx.notify();
    }

    pub fn close_item(
        &mut self,
        item: Entity<EditorView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let confirmed = confirm_close(&item, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            if confirmed.await {
                let _ = this.update_in(cx, |this, window, cx| this.take_item(&item, window, cx));
            }
        })
        .detach();
    }

    fn close_active_item(
        &mut self,
        _: &CloseActiveItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.active_item().cloned() {
            Some(item) => self.close_item(item, window, cx),
            // closing an empty pane closes the split
            None => cx.emit(PaneEvent::Empty),
        }
    }

    fn activate_next(&mut self, _: &ActivateNextItem, window: &mut Window, cx: &mut Context<Self>) {
        if !self.items.is_empty() {
            self.activate((self.active + 1) % self.items.len(), window, cx);
        }
    }

    fn activate_prev(&mut self, _: &ActivatePrevItem, window: &mut Window, cx: &mut Context<Self>) {
        if !self.items.is_empty() {
            let len = self.items.len();
            self.activate((self.active + len - 1) % len, window, cx);
        }
    }

    fn split_right(&mut self, _: &SplitRight, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PaneEvent::Split(SplitAxis::Horizontal));
    }

    fn split_down(&mut self, _: &SplitDown, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(PaneEvent::Split(SplitAxis::Vertical));
    }

    /// Drop of a tab: before `ix`, or at the end.
    fn handle_drop(
        &mut self,
        dragged: &DraggedTab,
        ix: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity();
        let item = dragged.item.clone();
        let mut target = ix.unwrap_or(self.items.len());
        if dragged.pane == this {
            let Some(from) = self.items.iter().position(|i| *i == item) else {
                return;
            };
            self.items.remove(from);
            if from < target {
                target -= 1;
            }
            self.items.insert(target.min(self.items.len()), item);
            self.activate(target.min(self.items.len() - 1), window, cx);
        } else {
            dragged
                .pane
                .update(cx, |source, cx| source.take_item(&item, window, cx));
            self.insert_item(target, item, window, cx);
        }
    }

    pub fn set_current(&mut self, current: bool) {
        self.current = current;
    }

    fn render_tab(
        &self,
        ix: usize,
        item: &Entity<EditorView>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme(cx).clone();
        let editor = item.read(cx);
        let title: SharedString = editor
            .path()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| t("без имени", "untitled").into())
            .into();
        let dirty = editor.is_dirty();
        let active = ix == self.active;
        let group = SharedString::from(format!("tab-{}", item.entity_id()));
        let dragged = DraggedTab {
            pane: cx.entity(),
            item: item.clone(),
            title: title.clone(),
        };
        let close_item = item.clone();
        let middle_item = item.clone();

        div()
            .id(("tab", item.entity_id()))
            .group(group.clone())
            .h_full()
            .relative()
            .pl_3()
            .pr_1p5()
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .border_r_1()
            .border_color(theme.border)
            .cursor_pointer()
            .text_color(if active { theme.text } else { theme.text_muted })
            .bg(if active {
                theme.editor_background
            } else {
                theme.panel_background
            })
            .when(!active, |el| el.hover(|el| el.bg(theme.element_hover)))
            // the active tab is part of the editor below it
            .when(active, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(px(2.))
                        .bg(if self.current {
                            theme.text_accent
                        } else {
                            theme.border
                        }),
                )
            })
            .child(title.clone())
            .child(
                div()
                    .id(("close", item.entity_id()))
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .hover(|el| el.bg(theme.element_selected).text_color(theme.text))
                    .relative()
                    // a dirty tab shows a dot that turns into ✕ on hover
                    .child(
                        div()
                            .absolute()
                            .when(!dirty, |el| el.hidden())
                            .group_hover(group.clone(), |s| s.invisible())
                            .size(px(8.))
                            .rounded_full()
                            .bg(theme.text_accent),
                    )
                    .child(
                        div()
                            .when(dirty || !active, |el| el.invisible())
                            .group_hover(group.clone(), |s| s.visible())
                            .child(icon("close", 12., theme.text_muted)),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_item(close_item.clone(), window, cx);
                    })),
            )
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if !event.is_middle_click() {
                        this.activate(ix, window, cx);
                    }
                }),
            )
            .on_aux_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if event.is_middle_click() {
                        this.close_item(middle_item.clone(), window, cx);
                    }
                }),
            )
            .on_drag(dragged, |tab, _, _, cx| {
                cx.new(|_| DraggedTabView(tab.title.clone()))
            })
            .drag_over::<DraggedTab>(move |style, _, _, cx| {
                style
                    .border_l_2()
                    .border_color(reicod_ui::theme(cx).text_accent)
            })
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                this.handle_drop(dragged, Some(ix), window, cx)
            }))
    }

    /// What to do first, with the keys of the current preset.
    fn render_empty(&self, window: &Window, cx: &App) -> impl IntoElement {
        use crate::workspace as w;
        let theme = theme(cx);
        // not the focused element's keys: the terminal may have the focus
        let workspace = gpui::KeyContext::parse(w::KEY_CONTEXT).unwrap_or_default();
        let row = |name: &'static str, what: &'static str, action: Box<dyn Action>| {
            let keys = window
                .bindings_for_action_in_context(action.as_ref(), workspace.clone())
                .last()
                .map(crate::keymap::binding_label);
            div()
                .id(name)
                .w_full()
                .h(px(32.))
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .rounded_md()
                .cursor_pointer()
                .hover(|el| el.bg(theme.element_hover))
                .child(icon(name, 15., theme.text_muted))
                .child(div().flex_1().text_color(theme.text).child(what))
                .children(keys.map(|keys| div().text_xs().text_color(theme.text_muted).child(keys)))
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .relative()
            .bg(theme.editor_background)
            .children(
                self.snow
                    .clone()
                    .map(|snow| div().absolute().inset_0().child(snow)),
            )
            .child(div().text_2xl().text_color(theme.text).child("ReiCod"))
            .child(
                div()
                    .mt_1()
                    .mb_5()
                    .text_color(theme.text_muted)
                    .child(t("Код и заметки о нём", "Your code and the notes about it")),
            )
            .child(
                div()
                    .w(px(340.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .child(row(
                        "folder",
                        t("Открыть папку", "Open folder"),
                        Box::new(w::OpenFolder),
                    ))
                    .child(row(
                        "file",
                        t("Открыть файл", "Open file"),
                        Box::new(w::ToggleFileFinder),
                    ))
                    .child(row(
                        "search",
                        t("Поиск по проекту", "Search the project"),
                        Box::new(w::SearchProject),
                    ))
                    .child(row(
                        "git",
                        t("Git-панель", "Git panel"),
                        Box::new(w::ToggleGitPanel),
                    ))
                    .child(row(
                        "terminal",
                        t("Терминал", "Terminal"),
                        Box::new(w::ToggleTerminal),
                    ))
                    .child(row(
                        "list",
                        t("Все команды", "All commands"),
                        Box::new(w::ToggleCommandPalette),
                    ))
                    .child(row(
                        "settings",
                        t("Настройки", "Settings"),
                        Box::new(w::OpenSettings),
                    )),
            )
    }
}

/// Asks to save a dirty editor. Resolves to false if the user cancelled.
pub fn confirm_close(item: &Entity<EditorView>, window: &mut Window, cx: &mut App) -> Task<bool> {
    if !item.read(cx).is_dirty() {
        return Task::ready(true);
    }
    let name = item
        .read(cx)
        .path()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| t("без имени", "untitled").into());
    let answer = window.prompt(
        PromptLevel::Warning,
        &crate::tr!(
            "Сохранить изменения в «{name}»?",
            "Save changes to \"{name}\"?",
            "Зберегти зміни в «{name}»?"
        ),
        Some(t(
            "Если не сохранить, изменения будут потеряны.",
            "Your changes will be lost if you don't save them.",
        )),
        &[
            t("Сохранить", "Save"),
            t("Не сохранять", "Don't save"),
            t("Отмена", "Cancel"),
        ],
        cx,
    );
    let item = item.clone();
    window.spawn(cx, async move |cx| match answer.await {
        Ok(0) => cx
            .update(|_, cx| item.update(cx, |e, cx| e.save_and_notify(cx)))
            .is_ok_and(|saved| saved),
        Ok(1) => true,
        _ => false,
    })
}

impl Focusable for Pane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let tabs: Vec<_> = self
            .items
            .clone()
            .iter()
            .enumerate()
            .map(|(ix, item)| self.render_tab(ix, item, cx).into_any_element())
            .collect();

        if self.items.is_empty() && Snow::wanted(cx) {
            if self.snow.is_none() {
                self.snow = Some(cx.new(|cx| Snow::new(window, cx)));
            }
        } else {
            self.snow = None;
        }

        let content = match self.active_item() {
            Some(item) => div()
                .flex_1()
                .min_h_0()
                .child(item.clone())
                .into_any_element(),
            None => div()
                .flex_1()
                .min_h_0()
                .child(self.render_empty(window, cx))
                .into_any_element(),
        };

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::close_active_item))
            .on_action(cx.listener(Self::activate_next))
            .on_action(cx.listener(Self::activate_prev))
            .on_action(cx.listener(Self::split_right))
            .on_action(cx.listener(Self::split_down))
            .size_full()
            .flex()
            .flex_col()
            .when(!self.items.is_empty(), |el| {
                el.child(
                    div()
                        .id("tab-bar")
                        .h(px(34.))
                        .flex_none()
                        .flex()
                        .bg(theme.panel_background)
                        .border_b_1()
                        .border_color(theme.border)
                        .overflow_x_scroll()
                        .children(tabs)
                        // empty space after the tabs takes drops too
                        .child(
                            div()
                                .id("tab-bar-end")
                                .flex_1()
                                .min_w(px(40.))
                                .h_full()
                                .drag_over::<DraggedTab>(|style, _, _, cx| {
                                    style.bg(reicod_ui::theme(cx).element_hover)
                                })
                                .on_drop(cx.listener(|this, dragged: &DraggedTab, window, cx| {
                                    this.handle_drop(dragged, None, window, cx)
                                })),
                        ),
                )
            })
            .child(
                div()
                    .id("pane-content")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .drag_over::<DraggedTab>(|style, _, _, cx| {
                        style.bg(reicod_ui::theme(cx).element_hover)
                    })
                    .on_drop(cx.listener(|this, dragged: &DraggedTab, window, cx| {
                        this.handle_drop(dragged, None, window, cx)
                    }))
                    .child(content),
            )
    }
}
