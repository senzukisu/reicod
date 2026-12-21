//! File tree sidebar. Emits `OpenFile`; the workspace decides what to do with it.

use crate::assets::icon;
use crate::i18n::t;
use std::path::{Path, PathBuf};

use gpui::{
    actions, div, prelude::*, px, uniform_list, App, Context, EventEmitter, FocusHandle, Focusable,
    MouseButton, ScrollStrategy, SharedString, UniformListScrollHandle, Window,
};
use reicod_ui::theme;
use reicod_workspace::{FileTree, VisibleEntry};

actions!(
    file_tree,
    [
        SelectPrev,
        SelectNext,
        Confirm,
        CollapseOrParent,
        ExpandOrChild
    ]
);

pub const KEY_CONTEXT: &str = "FileTree";

const ROW_HEIGHT: f32 = 24.;
const INDENT: f32 = 14.;

pub enum FileTreeEvent {
    OpenFile(PathBuf),
}

impl EventEmitter<FileTreeEvent> for FileTreePanel {}

pub struct FileTreePanel {
    focus_handle: FocusHandle,
    tree: Option<FileTree>,
    /// Flattened rows, rebuilt only when the tree changes.
    entries: Vec<VisibleEntry>,
    selected: Option<usize>,
    /// The file in the active tab.
    open_file: Option<PathBuf>,
    scroll_handle: UniformListScrollHandle,
}

impl FileTreePanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            tree: None,
            entries: Vec::new(),
            selected: None,
            open_file: None,
            scroll_handle: UniformListScrollHandle::new(),
        }
    }

    pub fn open_root(&mut self, root: &Path, cx: &mut Context<Self>) -> std::io::Result<()> {
        let tree = FileTree::open(root)?;
        self.entries = tree.visible_entries();
        self.tree = Some(tree);
        self.selected = None;
        cx.notify();
        Ok(())
    }

    pub fn root_name(&self) -> Option<SharedString> {
        self.tree
            .as_ref()
            .map(|t| SharedString::from(t.root_name().to_string()))
    }

    pub fn root_path(&self) -> Option<PathBuf> {
        self.tree.as_ref().map(|t| t.root_path().to_path_buf())
    }

    pub fn set_open_file(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.open_file != path {
            self.open_file = path;
            cx.notify();
        }
    }

    pub fn reveal(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(ix) = self.entries.iter().position(|e| e.path == path) {
            self.select(ix, cx);
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(tree) = &mut self.tree {
            let selected_path = self
                .selected
                .and_then(|ix| self.entries.get(ix))
                .map(|e| e.path.clone());
            tree.refresh();
            self.entries = tree.visible_entries();
            self.selected =
                selected_path.and_then(|p| self.entries.iter().position(|e| e.path == p));
            cx.notify();
        }
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = Some(ix);
        self.scroll_handle
            .scroll_to_item(ix, ScrollStrategy::Center);
        cx.notify();
    }

    fn activate(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(ix).cloned() else {
            return;
        };
        self.selected = Some(ix);
        if entry.is_dir {
            if let Some(tree) = &mut self.tree {
                tree.toggle(&entry.path);
                self.entries = tree.visible_entries();
            }
        } else {
            cx.emit(FileTreeEvent::OpenFile(entry.path));
        }
        cx.notify();
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        let ix = self.selected.map_or(0, |ix| ix.saturating_sub(1));
        if !self.entries.is_empty() {
            self.select(ix, cx);
        }
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        if self.entries.is_empty() {
            return;
        }
        let ix = self
            .selected
            .map_or(0, |ix| (ix + 1).min(self.entries.len() - 1));
        self.select(ix, cx);
    }

    fn confirm(&mut self, _: &Confirm, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.selected {
            self.activate(ix, cx);
        }
    }

    /// Collapse, or jump to the parent.
    fn collapse_or_parent(&mut self, _: &CollapseOrParent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected else { return };
        let entry = &self.entries[ix];
        if entry.is_dir && entry.expanded {
            self.activate(ix, cx);
        } else if entry.depth > 0 {
            let depth = entry.depth;
            if let Some(parent) = self.entries[..ix].iter().rposition(|e| e.depth < depth) {
                self.select(parent, cx);
            }
        }
    }

    /// Expand, or jump to the first child.
    fn expand_or_child(&mut self, _: &ExpandOrChild, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected else { return };
        let entry = &self.entries[ix];
        if !entry.is_dir {
            return;
        }
        if entry.expanded {
            if self
                .entries
                .get(ix + 1)
                .is_some_and(|e| e.depth > entry.depth)
            {
                self.select(ix + 1, cx);
            }
        } else {
            self.activate(ix, cx);
        }
    }

    fn render_entry(&self, ix: usize, focused: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let entry = &self.entries[ix];
        let is_selected = self.selected == Some(ix);

        let is_open = !entry.is_dir && self.open_file.as_ref() == Some(&entry.path);
        let chevron = entry.is_dir.then(|| {
            let name = if entry.expanded {
                "chevron-down"
            } else {
                "chevron-right"
            };
            icon(name, 12., theme.text_muted)
        });
        // a thin line under every parent folder's chevron
        let guides = (0..entry.depth).map(|level| {
            div()
                .absolute()
                .top_0()
                .left(px(14. + INDENT * level as f32))
                .w(px(1.))
                .h_full()
                .bg(theme.border)
        });

        div()
            .id(ix)
            .h(px(ROW_HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .pl(px(8. + INDENT * entry.depth as f32))
            .pr_2()
            .relative()
            .rounded_md()
            .children(guides)
            .text_color(if is_open {
                theme.text_accent
            } else if entry.is_dir {
                theme.text
            } else {
                theme.text_muted
            })
            .when(is_selected, |row| {
                row.bg(theme.element_selected)
                    .when(!is_open, |row| row.text_color(theme.text))
                    .when(focused, |row| {
                        row.border_1().border_color(theme.text_accent.opacity(0.5))
                    })
            })
            .hover(|row| row.bg(theme.element_hover))
            .cursor_pointer()
            .child(div().w(px(12.)).flex_none().children(chevron))
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(entry.name.clone()),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    this.activate(ix, cx);
                }),
            )
    }
}

impl Focusable for FileTreePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FileTreePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show_ignored = crate::settings::get(cx).files.show_ignored;
        if let Some(tree) = &mut self.tree {
            if tree.show_ignored() != show_ignored {
                tree.set_show_ignored(show_ignored);
                self.entries = tree.visible_entries();
                self.selected = None;
            }
        }
        let theme = theme(cx);
        let header = self
            .root_name()
            .unwrap_or_else(|| t("Папка не открыта", "No folder open").into());

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::collapse_or_parent))
            .on_action(cx.listener(Self::expand_or_child))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.panel_background)
            .text_size(px(theme.ui_font_size))
            .child(
                div()
                    .h(px(32.))
                    .px_3()
                    .flex()
                    .items_center()
                    .text_color(theme.text_muted)
                    .text_xs()
                    .child(header.to_uppercase()),
            )
            .child(
                uniform_list(
                    "file-tree",
                    self.entries.len(),
                    cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                        let focused = this.focus_handle.is_focused(window);
                        range
                            .map(|ix| this.render_entry(ix, focused, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .px_1()
                .flex_1()
                .track_scroll(&self.scroll_handle),
            )
    }
}
