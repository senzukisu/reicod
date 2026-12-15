//! Корневое представление окна: боковая панель + редактор + строка состояния.
//!
//! `Workspace` владеет дочерними entity (`Entity<FileTreePanel>`, `Entity<EditorView>`)
//! и связывает их подписками. В GPUI entity — это «умный указатель» на состояние,
//! которое хранится внутри `App`. Сам `Entity<T>` дешёво клонируется (как `Rc`),
//! а доступ к данным идёт через `entity.read(cx)` / `entity.update(cx, ...)` —
//! так GPUI гарантирует, что никто не держит две изменяемые ссылки одновременно,
//! без `RefCell` в пользовательском коде.

use std::path::{Path, PathBuf};

use gpui::{
    actions, div, prelude::*, px, App, Context, Entity, FocusHandle, Focusable, PathPromptOptions,
    PromptLevel, SharedString, Subscription, Window,
};
use reicod_editor::{Buffer, LineEnding};
use reicod_ui::{theme, Theme};

use crate::editor_view::{EditorEvent, EditorView};
use crate::file_tree_panel::{FileTreeEvent, FileTreePanel};
use crate::title_bar::render_title_bar;

actions!(
    workspace,
    [
        OpenFolder,
        ToggleTheme,
        FocusFileTree,
        FocusEditor,
        RefreshFileTree
    ]
);

pub const KEY_CONTEXT: &str = "Workspace";

pub struct Workspace {
    focus_handle: FocusHandle,
    file_tree: Entity<FileTreePanel>,
    editor: Option<Entity<EditorView>>,
    /// Сообщение в строке состояния (ошибка открытия/сохранения и т.п.).
    message: Option<SharedString>,
    /// Подписки живут, пока живёт значение `Subscription`; при drop — отписка (RAII).
    _subscriptions: Vec<Subscription>,
    editor_subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let file_tree = cx.new(FileTreePanel::new);
        let subscription =
            cx.subscribe_in(
                &file_tree,
                window,
                |this, _, event, window, cx| match event {
                    FileTreeEvent::OpenFile(path) => this.open_file(path.clone(), window, cx),
                },
            );

        // Не даём закрыть окно с несохранёнными изменениями без вопроса.
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let Some(this) = this.upgrade() else {
                return true;
            };
            let dirty = this
                .read(cx)
                .editor
                .as_ref()
                .is_some_and(|e| e.read(cx).is_dirty());
            if !dirty {
                return true;
            }
            this.update(cx, |this, cx| {
                this.confirm_discard(window, cx, |_, window, _| window.remove_window())
            });
            false
        });

        Self {
            focus_handle: cx.focus_handle(),
            file_tree,
            editor: None,
            message: None,
            _subscriptions: vec![subscription],
            editor_subscriptions: Vec::new(),
        }
    }

    pub fn open_folder_path(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let result = self
            .file_tree
            .update(cx, |tree, cx| tree.open_root(root, cx));
        match result {
            Ok(()) => {
                self.message = None;
                self.update_title(window, cx);
                self.file_tree.focus_handle(cx).focus(window, cx);
            }
            Err(err) => {
                self.message = Some(format!("Не удалось открыть {}: {err}", root.display()).into())
            }
        }
        cx.notify();
    }

    /// Открыть файл. Если в текущем есть несохранённые правки — спросим.
    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.read(cx).path().as_deref() == Some(&path))
        {
            self.focus_editor(&FocusEditor, window, cx);
            return;
        }
        let dirty = self.editor.as_ref().is_some_and(|e| e.read(cx).is_dirty());
        if dirty {
            self.confirm_discard(window, cx, move |this, window, cx| {
                this.open_file_now(path, window, cx)
            });
        } else {
            self.open_file_now(path, window, cx);
        }
    }

    fn open_file_now(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match Buffer::open(&path) {
            Ok(buffer) => {
                let editor = cx.new(|cx| EditorView::new(buffer, cx));
                // Перерисовываем строку состояния, когда меняется редактор (курсор, «грязность»).
                let observe = cx.observe_in(&editor, window, |this, _, window, cx| {
                    this.update_title(window, cx);
                    cx.notify();
                });
                let events = cx.subscribe(&editor, |this, _, event: &EditorEvent, cx| {
                    this.message = match event {
                        EditorEvent::Saved(path) => {
                            Some(format!("Сохранено: {}", path.display()).into())
                        }
                        EditorEvent::SaveFailed(err) => {
                            Some(format!("Ошибка сохранения: {err}").into())
                        }
                    };
                    cx.notify();
                });
                self.editor_subscriptions = vec![observe, events];
                editor.focus_handle(cx).focus(window, cx);
                self.editor = Some(editor);
                self.message = None;
                self.file_tree.update(cx, |tree, cx| tree.reveal(&path, cx));
            }
            Err(err) => self.message = Some(format!("{}: {err}", path.display()).into()),
        }
        self.update_title(window, cx);
        cx.notify();
    }

    /// Диалог «Сохранить изменения?». `then` вызывается, если пользователь не нажал «Отмена».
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
        // Ответ придёт асинхронно: ждём его в задаче, привязанной к окну.
        cx.spawn_in(window, async move |this, cx| {
            let Ok(choice) = answer.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                match choice {
                    0 => {
                        let saved = editor.update(cx, |e, _| e.save_now());
                        if let Err(err) = saved {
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

    /// Заголовок: «файл ● — проект — ReiCod». Показываем в своём заголовке окна
    /// и передаём системе (его видно на панели задач и в Alt+Tab).
    fn title(&self, cx: &App) -> String {
        let mut title = String::new();
        if let Some(editor) = &self.editor {
            let editor = editor.read(cx);
            if let Some(name) = editor
                .path()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            {
                title.push_str(&name);
                if editor.is_dirty() {
                    title.push_str(" ●");
                }
                title.push_str(" — ");
            }
        }
        if let Some(root) = self.file_tree.read(cx).root_name() {
            title.push_str(&root);
            title.push_str(" — ");
        }
        title.push_str("ReiCod");
        title
    }

    fn update_title(&self, window: &mut Window, cx: &App) {
        window.set_window_title(&self.title(cx));
    }

    // --- действия ---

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
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.open_folder_path(&path, window, cx)
            });
        })
        .detach();
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        Theme::toggle(cx);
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
    }

    // --- отрисовка ---

    fn render_status_bar(&self, cx: &App) -> impl IntoElement {
        let theme = theme(cx);
        let mut left = div().flex().items_center().gap_3();
        let mut right = div().flex().items_center().gap_3();

        if let Some(editor) = &self.editor {
            let editor = editor.read(cx);
            let state = editor.state();
            if let Some(path) = editor.path() {
                let shown = self
                    .file_tree
                    .read(cx)
                    .root_path()
                    .and_then(|root| path.strip_prefix(root).ok().map(Path::to_path_buf))
                    .unwrap_or(path);
                left = left.child(shown.display().to_string());
            }
            if editor.is_dirty() {
                left = left.child(div().text_color(theme.text_accent).child("● изменён"));
            }
            let (line, col) = state.cursor_point();
            let sel = state.selection().range().len();
            let mut pos = format!("Стр {}, Кол {}", line + 1, col + 1);
            if sel > 0 {
                pos.push_str(&format!(" (выделено {sel})"));
            }
            right = right
                .child(pos)
                .child(match state.buffer().line_ending() {
                    LineEnding::Lf => "LF",
                    LineEnding::CrLf => "CRLF",
                })
                .child("UTF-8");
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

    fn render_empty_editor(&self, cx: &App) -> impl IntoElement {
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
                    .text_2xl()
                    .text_color(theme.text_muted)
                    .mb_4()
                    .child("ReiCod"),
            )
            .child(hint("Ctrl+O", "Открыть папку"))
            .child(hint("Ctrl+Shift+E", "Дерево файлов"))
            .child(hint("Ctrl+S", "Сохранить"))
            .child(hint("Ctrl+K Ctrl+T", "Сменить тему"))
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let title = self.title(cx);
        let editor_area = match &self.editor {
            Some(editor) => div().size_full().child(editor.clone()),
            None => div().size_full().child(self.render_empty_editor(cx)),
        };

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::open_folder))
            .on_action(cx.listener(Self::toggle_theme))
            .on_action(cx.listener(Self::focus_file_tree))
            .on_action(cx.listener(Self::focus_editor))
            .on_action(cx.listener(Self::refresh_file_tree))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.ui_font_family.clone())
            .text_size(px(theme.ui_font_size))
            .child(render_title_bar(title.into(), window, cx))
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
