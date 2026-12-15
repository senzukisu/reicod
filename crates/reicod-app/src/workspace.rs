use std::path::{Path, PathBuf};

use gpui::{
    actions, div, prelude::*, px, App, Context, Entity, FocusHandle, Focusable, PathPromptOptions,
    PromptLevel, SharedString, Subscription, Window,
};
use reicod_editor::{Buffer, LineEnding};
use reicod_settings::ThemeMode;
use reicod_ui::theme;

use crate::editor_view::{EditorEvent, EditorView};
use crate::file_tree_panel::{FileTreeEvent, FileTreePanel};
use crate::title_bar::{self, TitleBar};

actions!(
    workspace,
    [
        OpenFolder,
        OpenSettings,
        OpenSettingsFile,
        ToggleTheme,
        FocusFileTree,
        FocusEditor,
        RefreshFileTree
    ]
);

pub const KEY_CONTEXT: &str = "Workspace";

pub struct Workspace {
    focus_handle: FocusHandle,
    title_bar: Entity<TitleBar>,
    file_tree: Entity<FileTreePanel>,
    editor: Option<Entity<EditorView>>,
    /// Shown in the status bar (save errors etc.).
    message: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
    editor_subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title_bar = cx.new(|_| TitleBar::new());
        let file_tree = cx.new(FileTreePanel::new);

        let subscriptions = vec![
            cx.subscribe_in(
                &file_tree,
                window,
                |this, _, event, window, cx| match event {
                    FileTreeEvent::OpenFile(path) => this.open_file(path.clone(), window, cx),
                },
            ),
            // the branch may change outside of ReiCod, re-read it when the window gets focus
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.update_title_bar(cx);
                    crate::settings::reload(cx);
                }
            }),
        ];

        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let Some(this) = this.upgrade() else {
                return true;
            };
            if !this.read(cx).has_unsaved_changes(cx) {
                return true;
            }
            this.update(cx, |this, cx| {
                this.confirm_discard(window, cx, |_, window, _| window.remove_window())
            });
            false
        });

        Self {
            focus_handle: cx.focus_handle(),
            title_bar,
            file_tree,
            editor: None,
            message: None,
            _subscriptions: subscriptions,
            editor_subscriptions: Vec::new(),
        }
    }

    pub fn open_folder_path(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match self
            .file_tree
            .update(cx, |tree, cx| tree.open_root(root, cx))
        {
            Ok(()) => {
                self.message = None;
                self.file_tree.focus_handle(cx).focus(window, cx);
            }
            Err(err) => {
                self.message = Some(format!("Не удалось открыть {}: {err}", root.display()).into())
            }
        }
        self.update_title_bar(cx);
        self.update_window_title(window, cx);
        cx.notify();
    }

    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let already_open = self
            .editor
            .as_ref()
            .is_some_and(|e| e.read(cx).path().as_deref() == Some(&path));
        if already_open {
            self.focus_editor(&FocusEditor, window, cx);
        } else if self.has_unsaved_changes(cx) {
            self.confirm_discard(window, cx, move |this, window, cx| {
                this.open_file_now(path, window, cx)
            });
        } else {
            self.open_file_now(path, window, cx);
        }
    }

    fn open_file_now(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let buffer = match Buffer::open(&path) {
            Ok(buffer) => buffer,
            Err(err) => {
                self.message = Some(format!("{}: {err}", path.display()).into());
                cx.notify();
                return;
            }
        };

        let editor = cx.new(|cx| EditorView::new(buffer, cx));
        self.editor_subscriptions = vec![
            cx.observe_in(&editor, window, |this, _, window, cx| {
                this.update_window_title(window, cx);
                cx.notify();
            }),
            cx.subscribe(&editor, |this, _, event: &EditorEvent, cx| {
                this.message = Some(match event {
                    EditorEvent::Saved(path) => {
                        if crate::settings::is_settings_file(path, cx) {
                            crate::settings::reload(cx);
                        }
                        format!("Сохранено: {}", path.display()).into()
                    }
                    EditorEvent::SaveFailed(err) => format!("Ошибка сохранения: {err}").into(),
                });
                cx.notify();
            }),
        ];
        editor.focus_handle(cx).focus(window, cx);
        self.editor = Some(editor);
        self.message = None;
        self.file_tree.update(cx, |tree, cx| tree.reveal(&path, cx));
        self.update_window_title(window, cx);
        cx.notify();
    }

    fn has_unsaved_changes(&self, cx: &App) -> bool {
        self.editor.as_ref().is_some_and(|e| e.read(cx).is_dirty())
    }

    /// Asks "save changes?" and runs `then` unless the user cancels.
    fn confirm_discard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let name = editor
            .read(cx)
            .path()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "без имени".into());
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Сохранить изменения в «{name}»?"),
            Some("Если не сохранить, изменения будут потеряны."),
            &["Сохранить", "Не сохранять", "Отмена"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(choice) = answer.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                match choice {
                    0 => {
                        if let Err(err) = editor.update(cx, |e, _| e.save_now()) {
                            this.message = Some(format!("Ошибка сохранения: {err}").into());
                            cx.notify();
                            return;
                        }
                    }
                    1 => {}
                    _ => return,
                }
                then(this, window, cx);
            });
        })
        .detach();
    }

    fn update_title_bar(&self, cx: &mut Context<Self>) {
        let tree = self.file_tree.read(cx);
        let project = tree.root_name();
        let branch = tree
            .root_path()
            .and_then(|root| reicod_workspace::git::current_branch(&root))
            .map(SharedString::from);
        self.title_bar
            .update(cx, |bar, cx| bar.set_project(project, branch, cx));
    }

    /// The OS window title (taskbar, Alt+Tab): "file ● — project — ReiCod".
    fn update_window_title(&self, window: &mut Window, cx: &App) {
        let mut parts = Vec::new();
        if let Some(editor) = &self.editor {
            let editor = editor.read(cx);
            if let Some(name) = editor
                .path()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            {
                parts.push(if editor.is_dirty() {
                    format!("{name} ●")
                } else {
                    name
                });
            }
        }
        if let Some(root) = self.file_tree.read(cx).root_name() {
            parts.push(root.to_string());
        }
        parts.push("ReiCod".into());
        window.set_window_title(&parts.join(" — "));
    }

    fn open_folder(&mut self, _: &OpenFolder, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Открыть папку".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.open_folder_path(&path, window, cx)
                });
            }
        })
        .detach();
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        let next = match crate::settings::get(cx).theme {
            ThemeMode::Dark => "light",
            ThemeMode::Light => "dark",
        };
        crate::settings::update(cx, |file| file.set(&["theme"], next));
    }

    fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = window.window_handle().downcast::<Workspace>() else {
            return;
        };
        crate::settings_window::open(workspace, cx);
    }

    fn open_settings_file(
        &mut self,
        _: &OpenSettingsFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings_in_editor(window, cx);
    }

    pub fn open_settings_in_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = crate::settings::path(cx) else {
            self.message = Some("Не найдена папка настроек".into());
            cx.notify();
            return;
        };
        match crate::settings::ensure_file(&path) {
            Ok(_) => self.open_file(path, window, cx),
            Err(err) => {
                self.message = Some(format!("{}: {err}", path.display()).into());
                cx.notify();
            }
        }
    }

    fn focus_file_tree(&mut self, _: &FocusFileTree, window: &mut Window, cx: &mut Context<Self>) {
        self.file_tree.focus_handle(cx).focus(window, cx);
    }

    fn focus_editor(&mut self, _: &FocusEditor, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.editor {
            editor.focus_handle(cx).focus(window, cx);
        }
    }

    fn refresh_file_tree(&mut self, _: &RefreshFileTree, _: &mut Window, cx: &mut Context<Self>) {
        self.file_tree.update(cx, |tree, cx| tree.refresh(cx));
        self.update_title_bar(cx);
    }

    fn close_menu(&mut self, _: &title_bar::CloseMenu, _: &mut Window, cx: &mut Context<Self>) {
        self.title_bar.update(cx, |bar, cx| bar.close_menu(cx));
    }

    fn render_status_bar(&self, cx: &App) -> impl IntoElement {
        let theme = theme(cx);
        let mut left = div().flex().items_center().gap_3();
        let mut right = div().flex().items_center().gap_3();

        if let Some(editor) = &self.editor {
            let editor = editor.read(cx);
            let state = editor.state();
            if let Some(path) = editor.path() {
                let root = self.file_tree.read(cx).root_path();
                let relative = root
                    .and_then(|root| path.strip_prefix(root).ok().map(Path::to_path_buf))
                    .unwrap_or(path);
                left = left.child(relative.display().to_string());
            }
            if editor.is_dirty() {
                left = left.child(div().text_color(theme.text_accent).child("● изменён"));
            }

            let (line, col) = state.cursor_point();
            let selected = state.selection().range().len();
            let mut position = format!("Стр {}, Кол {}", line + 1, col + 1);
            if selected > 0 {
                position.push_str(&format!(" (выделено {selected})"));
            }
            let line_ending = match state.buffer().line_ending() {
                LineEnding::Lf => "LF",
                LineEnding::CrLf => "CRLF",
            };
            right = right.child(position).child(line_ending).child("UTF-8");
            right = right.child(editor.language_name().unwrap_or("Текст").to_owned());
        }
        for error in crate::settings::errors(cx) {
            left = left.child(div().text_color(theme.error).child(error.clone()));
        }
        if let Some(message) = &self.message {
            left = left.child(div().text_color(theme.text_accent).child(message.clone()));
        }

        div()
            .h(px(26.))
            .flex_none()
            .px_3()
            .flex()
            .items_center()
            .justify_between()
            .bg(theme.status_bar_background)
            .border_t_1()
            .border_color(theme.border)
            .text_color(theme.text_muted)
            .text_xs()
            .child(left)
            .child(right)
    }

    fn render_welcome(&self, cx: &App) -> impl IntoElement {
        let theme = theme(cx);
        let hint = |keys: &'static str, what: &'static str| {
            div()
                .flex()
                .gap_4()
                .child(
                    div()
                        .w(px(150.))
                        .text_right()
                        .text_color(theme.text_muted)
                        .child(keys),
                )
                .child(div().text_color(theme.text).child(what))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(theme.editor_background)
            .child(
                div()
                    .mb_4()
                    .text_2xl()
                    .text_color(theme.text_muted)
                    .child("ReiCod"),
            )
            .child(hint("Ctrl+O", "Открыть папку"))
            .child(hint("Ctrl+Shift+E", "Дерево файлов"))
            .child(hint("Ctrl+S", "Сохранить"))
            .child(hint("Ctrl+,", "Настройки"))
            .child(hint("Ctrl+K Ctrl+T", "Сменить тему"))
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let editor_area = match &self.editor {
            Some(editor) => div().size_full().child(editor.clone()),
            None => div().size_full().child(self.render_welcome(cx)),
        };

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::toggle_theme))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::open_settings_file))
            .on_action(cx.listener(Self::focus_file_tree))
            .on_action(cx.listener(Self::focus_editor))
            .on_action(cx.listener(Self::refresh_file_tree))
            .on_action(cx.listener(Self::close_menu))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.ui_font_family.clone())
            .text_size(px(theme.ui_font_size))
            .child(self.title_bar.clone())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .w(px(260.))
                            .flex_none()
                            .h_full()
                            .border_r_1()
                            .border_color(theme.border)
                            .child(self.file_tree.clone()),
                    )
                    .child(div().flex_1().min_w_0().h_full().child(editor_area)),
            )
            .child(self.render_status_bar(cx))
    }
}
