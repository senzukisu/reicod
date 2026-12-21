use std::path::{Path, PathBuf};

use crate::i18n::t;
use gpui::{
    actions, div, prelude::*, px, Action, AnyElement, App, Context, Entity, FocusHandle, Focusable,
    PathPromptOptions, PromptLevel, SharedString, Subscription, Task, Window,
};
use reicod_editor::{Buffer, LineEnding};
use reicod_notes::Vault;
use reicod_settings::ThemeMode;
use reicod_ui::theme;
use reicod_workspace::pane_group::{Member, PaneGroup, SplitAxis};

use crate::editor_view::{EditorEvent, EditorView};
use crate::file_tree_panel::{FileTreeEvent, FileTreePanel};
use crate::git_picker::{GitMode, GitPicker, GitPickerEvent};
use crate::pane::{self, Pane, PaneEvent};
use crate::picker::{Picker, PickerEvent, PickerItem};
use crate::terminal_panel::{self, TerminalPanel, TerminalPanelEvent};
use crate::title_bar::{self, TitleBar};
use crate::{editor_view as editor, Quit};

actions!(
    workspace,
    [
        OpenFolder,
        OpenSettings,
        OpenSettingsFile,
        ToggleTheme,
        FocusFileTree,
        ToggleFileTree,
        ToggleGitPanel,
        FocusEditor,
        RefreshFileTree,
        ToggleCommandPalette,
        ToggleFileFinder,
        SearchProject,
        ToggleTerminal,
        NewTerminal,
        About,
        OpenDocs,
        OpenKeymapDocs,
        OpenChangelog,
        ReportIssue,
        SwitchBranch,
        SwitchWorktree,
        OpenKeymapSettings,
        OpenExtensions,
        SignIn,
        SignOut,
        OpenWebProfile,
        CheckForUpdates,
        ToggleNotesPanel,
        TogglePreview,
        StartDebugging,
        StopDebugging,
        PauseDebugging,
        StepOver,
        StepInto,
        StepOut,
        ToggleDebugPanel,
        NewNote,
        SearchTags,
        PublishNote,
        UnpublishNote,
        OpenMyNotes,
        SyncNotes,
        ShowHideTerminal
    ]
);

pub const KEY_CONTEXT: &str = "Workspace";

pub const REPO: &str = "senzukisu/reicod";
pub const REPO_URL: &str = "https://github.com/senzukisu/reicod";

/// Notes are synced this long after the last save, so typing doesn't push every few seconds.
const NOTES_SYNC_DELAY: std::time::Duration = std::time::Duration::from_secs(20);

/// Ctrl+P stops listing after this many files.
const MAX_PROJECT_FILES: usize = 50_000;

/// Everything the command palette offers, in the order shown for an empty query.
pub fn commands() -> Vec<(&'static str, Box<dyn Action>)> {
    vec![
        (t("Открыть файл", "Open file"), Box::new(ToggleFileFinder)),
        (
            t("Поиск по проекту", "Search the project"),
            Box::new(SearchProject),
        ),
        (t("Открыть папку", "Open folder"), Box::new(OpenFolder)),
        (t("Сохранить", "Save"), Box::new(editor::Save)),
        (
            t("Закрыть вкладку", "Close tab"),
            Box::new(pane::CloseActiveItem),
        ),
        (
            t("Следующая вкладка", "Next tab"),
            Box::new(pane::ActivateNextItem),
        ),
        (
            t("Предыдущая вкладка", "Previous tab"),
            Box::new(pane::ActivatePrevItem),
        ),
        (
            t("Разделить вправо", "Split right"),
            Box::new(pane::SplitRight),
        ),
        (t("Разделить вниз", "Split down"), Box::new(pane::SplitDown)),
        (t("Отменить", "Undo"), Box::new(editor::Undo)),
        (t("Повторить", "Redo"), Box::new(editor::Redo)),
        (t("Выделить всё", "Select all"), Box::new(editor::SelectAll)),
        (t("Найти", "Find"), Box::new(editor::Find)),
        (
            t("Найти и заменить", "Find and replace"),
            Box::new(editor::FindAndReplace),
        ),
        (t("Дерево файлов", "File tree"), Box::new(FocusFileTree)),
        (
            t(
                "Показать / скрыть дерево файлов",
                "Show / hide the file tree",
            ),
            Box::new(ToggleFileTree),
        ),
        (
            t("Обновить дерево файлов", "Refresh file tree"),
            Box::new(RefreshFileTree),
        ),
        (t("Настройки", "Settings"), Box::new(OpenSettings)),
        (
            t("Открыть settings.toml", "Open settings.toml"),
            Box::new(OpenSettingsFile),
        ),
        (t("Новая заметка", "New note"), Box::new(NewNote)),
        (
            t("Предпросмотр заметки", "Note preview"),
            Box::new(TogglePreview),
        ),
        (t("Заметки по тегу", "Notes by tag"), Box::new(SearchTags)),
        (
            t(
                "Опубликовать заметку на сайте",
                "Publish the note on the website",
            ),
            Box::new(PublishNote),
        ),
        (
            t("Убрать заметку с сайта", "Take the note off the website"),
            Box::new(UnpublishNote),
        ),
        (t("Мои заметки", "My notes"), Box::new(OpenMyNotes)),
        (
            t("Синхронизировать заметки", "Sync notes"),
            Box::new(SyncNotes),
        ),
        (
            t("Панель заметки", "Note panel"),
            Box::new(ToggleNotesPanel),
        ),
        (t("Терминал", "Terminal"), Box::new(ToggleTerminal)),
        (t("Git-панель", "Git panel"), Box::new(ToggleGitPanel)),
        (
            t("Начать отладку / продолжить", "Start debugging / continue"),
            Box::new(StartDebugging),
        ),
        (
            t("Остановить отладку", "Stop debugging"),
            Box::new(StopDebugging),
        ),
        (
            t("Панель отладки", "Debug panel"),
            Box::new(ToggleDebugPanel),
        ),
        (t("Новый терминал", "New terminal"), Box::new(NewTerminal)),
        (t("Сменить тему", "Toggle theme"), Box::new(ToggleTheme)),
        (
            t("Переключить ветку", "Switch branch"),
            Box::new(SwitchBranch),
        ),
        (t("Worktree", "Switch worktree"), Box::new(SwitchWorktree)),
        (
            t("Войти через GitHub", "Sign in with GitHub"),
            Box::new(SignIn),
        ),
        (
            t("Выйти из GitHub", "Sign out of GitHub"),
            Box::new(SignOut),
        ),
        (
            t("Проверить обновления", "Check for updates"),
            Box::new(CheckForUpdates),
        ),
        (t("О ReiCod", "About ReiCod"), Box::new(About)),
        (t("Документация", "Documentation"), Box::new(OpenDocs)),
        (
            t("Сообщить об ошибке", "Report a bug"),
            Box::new(ReportIssue),
        ),
        (t("Выход", "Quit"), Box::new(Quit)),
    ]
}

struct Modal {
    picker: Entity<Picker>,
    kind: ModalKind,
    /// Focus goes back here when the modal closes.
    restore_focus: Option<FocusHandle>,
    _subscription: Subscription,
}

enum ModalKind {
    Commands(Vec<Box<dyn Action>>),
    Files { root: PathBuf, files: Vec<String> },
    Tags(Vec<String>),
    Notes(Vec<PathBuf>),
}

pub struct Workspace {
    focus_handle: FocusHandle,
    title_bar: Entity<TitleBar>,
    file_tree: Entity<FileTreePanel>,
    panes: PaneGroup<Entity<Pane>>,
    active_pane: Entity<Pane>,
    /// Shown in the status bar (save errors etc.).
    message: Option<SharedString>,
    /// The message shown as a toast, and since when; it fades after a few seconds.
    toast: Option<(SharedString, std::time::Instant)>,
    /// When a popup was last closed by a click outside it. The same click must not
    /// open it again when it lands on the button that opens it.
    dismissed_at: Option<std::time::Instant>,
    _subscriptions: Vec<Subscription>,
    pane_subscriptions: Vec<(Entity<Pane>, Vec<Subscription>)>,
    modal: Option<Modal>,
    /// Ctrl+Shift+F, and where the focus goes back to.
    project_search: Option<(
        Entity<crate::project_search::ProjectSearch>,
        Option<FocusHandle>,
        Subscription,
    )>,
    git_picker: Option<(Entity<GitPicker>, Option<FocusHandle>, Subscription)>,
    terminal_panel: Entity<TerminalPanel>,
    terminal_open: bool,
    /// Notes of the open folder, read in the background.
    vault: Option<Vault>,
    notes_open: bool,
    _vault_scan: Option<Task<()>>,
    /// The open folder and its files, for code links in notes.
    project: Option<(PathBuf, std::sync::Arc<Vec<String>>)>,
    preview: Entity<crate::markdown_preview::MarkdownPreview>,
    preview_open: bool,
    tree_open: bool,
    git_panel: Entity<crate::git_panel::GitPanel>,
    /// The git panel takes the file tree's place.
    git_open: bool,
    /// The next sync of the notes folder, a little after the last save.
    notes_sync: Option<Task<()>>,
    notes_synced: Option<std::time::Instant>,
    debug_panel: Entity<crate::debugger::DebugPanel>,
    debug_open: bool,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title_bar = cx.new(TitleBar::new);
        let file_tree = cx.new(FileTreePanel::new);
        let git_panel = cx.new(crate::git_panel::GitPanel::new);
        let me = cx.weak_entity();
        let preview = cx.new(|_| crate::markdown_preview::MarkdownPreview::new(me));

        let subscriptions = vec![
            cx.subscribe_in(
                &file_tree,
                window,
                |this, _, event, window, cx| match event {
                    FileTreeEvent::OpenFile(path) => this.open_file(path.clone(), window, cx),
                },
            ),
            cx.subscribe_in(&git_panel, window, |this, _, event, window, cx| {
                use crate::git_panel::GitPanelEvent;
                match event {
                    GitPanelEvent::OpenFile(path) => this.open_file(path.clone(), window, cx),
                    GitPanelEvent::Changed => {
                        this.reload_from_disk(window, cx);
                        for pane in this.panes.panes() {
                            for item in pane.read(cx).items().to_vec() {
                                item.update(cx, |editor, cx| editor.git_changed(cx));
                            }
                        }
                        this.update_title_bar(cx);
                    }
                }
            }),
            // the branch may change outside of ReiCod, re-read it when the window gets focus
            cx.observe_window_activation(window, |this, window, cx| {
                let active = window.is_window_active();
                this.git_panel
                    .update(cx, |panel, _| panel.set_window_active(active));
                if window.is_window_active() {
                    this.update_title_bar(cx);
                    if this.git_open {
                        this.git_panel.update(cx, |panel, cx| panel.refresh(cx));
                    }
                    crate::sync::window_activated(cx);
                    // notes written on another computer since
                    let stale = this
                        .notes_synced
                        .is_none_or(|at| at.elapsed() > std::time::Duration::from_secs(60));
                    if stale && this.notes_folder_open(cx) {
                        this.schedule_notes_sync(std::time::Duration::ZERO, window, cx);
                    }
                    crate::settings::reload(cx);
                    // a commit made elsewhere moves what the git gutter compares with
                    for pane in this.panes.panes() {
                        for item in pane.read(cx).items().to_vec() {
                            item.update(cx, |editor, cx| editor.git_changed(cx));
                        }
                    }
                }
            }),
        ];

        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let Some(this) = this.upgrade() else {
                return true;
            };
            if this.read(cx).dirty_editors(cx).is_empty() {
                return true;
            }
            this.update(cx, |this, cx| this.confirm_close_window(window, cx));
            false
        });

        let terminal_panel = cx.new(TerminalPanel::new);
        let mut subscriptions = subscriptions;
        subscriptions.push(cx.subscribe_in(
            &terminal_panel,
            window,
            |this, _, event, window, cx| match event {
                TerminalPanelEvent::Empty => {
                    this.terminal_open = false;
                    this.active_pane.read(cx).focus_target(cx).focus(window, cx);
                    cx.notify();
                }
            },
        ));

        let debug_panel = cx.new(crate::debugger::DebugPanel::new);
        subscriptions.push(
            cx.subscribe_in(
                &debug_panel,
                window,
                |this, _, event, window, cx| match event {
                    crate::debugger::DebugPanelEvent::Show(path, line) => {
                        this.open_file_at(path.clone(), *line, window, cx);
                    }
                },
            ),
        );

        let pane = cx.new(|cx| Pane::new(window, cx));
        let mut this = Self {
            focus_handle: cx.focus_handle(),
            title_bar,
            file_tree,
            panes: PaneGroup::new(pane.clone()),
            active_pane: pane.clone(),
            message: None,
            toast: None,
            dismissed_at: None,
            _subscriptions: subscriptions,
            pane_subscriptions: Vec::new(),
            modal: None,
            project_search: None,
            git_picker: None,
            terminal_panel,
            terminal_open: false,
            vault: None,
            notes_open: true,
            _vault_scan: None,
            project: None,
            preview,
            preview_open: false,
            tree_open: true,
            git_panel,
            git_open: false,
            notes_sync: None,
            notes_synced: None,
            debug_panel,
            debug_open: false,
        };
        this.watch_pane(&pane, window, cx);
        this
    }

    fn watch_pane(&mut self, pane: &Entity<Pane>, window: &mut Window, cx: &mut Context<Self>) {
        let subscriptions = vec![
            cx.observe_in(pane, window, |this, _, window, cx| {
                this.update_window_title(window, cx);
                cx.notify();
            }),
            cx.subscribe_in(pane, window, Self::handle_pane_event),
        ];
        self.pane_subscriptions.push((pane.clone(), subscriptions));
    }

    fn handle_pane_event(
        &mut self,
        pane: &Entity<Pane>,
        event: &PaneEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PaneEvent::Focused => {
                if self.active_pane != *pane {
                    self.active_pane = pane.clone();
                    self.update_window_title(window, cx);
                    cx.notify();
                }
            }
            PaneEvent::Split(axis) => self.split_pane(pane.clone(), *axis, window, cx),
            PaneEvent::Empty => {
                if self.panes.remove(pane) {
                    self.pane_subscriptions.retain(|(p, _)| p != pane);
                    if self.active_pane == *pane {
                        self.active_pane = self.panes.panes()[0].clone();
                    }
                    self.active_pane.read(cx).focus_target(cx).focus(window, cx);
                }
                self.update_window_title(window, cx);
                cx.notify();
            }
            PaneEvent::Editor(EditorEvent::FollowLink(target)) => {
                self.follow_link(target, window, cx);
            }
            PaneEvent::Editor(event) => {
                self.message = Some(match event {
                    EditorEvent::FollowLink(_) => return,
                    EditorEvent::Saved(path) => {
                        if self.git_open {
                            self.git_panel.update(cx, |panel, cx| panel.refresh(cx));
                        }
                        if crate::sync::is_in_notes_folder(path, cx) {
                            self.schedule_notes_sync(NOTES_SYNC_DELAY, window, cx);
                        }
                        if crate::settings::is_settings_file(path, cx) {
                            crate::settings::reload(cx);
                        }
                        if let (Some(vault), true) = (&mut self.vault, reicod_notes::is_note(path))
                        {
                            if let Ok(text) = std::fs::read_to_string(path) {
                                vault.update(path.clone(), &text);
                            }
                        }
                        {
                            let path = path.display();
                            crate::tr!("Сохранено: {path}", "Saved {path}", "Збережено: {path}")
                                .into()
                        }
                    }
                    EditorEvent::SaveFailed(err) => crate::tr!(
                        "Ошибка сохранения: {err}",
                        "Couldn't save: {err}",
                        "Помилка збереження: {err}"
                    )
                    .into(),
                });
                cx.notify();
            }
        }
    }

    /// A new pane next to `pane`; the active tab moves there if something stays behind.
    fn split_pane(
        &mut self,
        pane: Entity<Pane>,
        axis: SplitAxis,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_pane = cx.new(|cx| Pane::new(window, cx));
        self.watch_pane(&new_pane, window, cx);
        self.panes.split(&pane, new_pane.clone(), axis);

        let moved = pane
            .read(cx)
            .active_item()
            .cloned()
            .filter(|_| pane.read(cx).items().len() > 1);
        if let Some(item) = moved {
            pane.update(cx, |pane, cx| pane.take_item(&item, window, cx));
            new_pane.update(cx, |pane, cx| pane.add_item(item, window, cx));
        }
        self.active_pane = new_pane.clone();
        new_pane.read(cx).focus_target(cx).focus(window, cx);
        cx.notify();
    }

    pub fn active_editor(&self, cx: &App) -> Option<Entity<EditorView>> {
        self.active_pane.read(cx).active_item().cloned()
    }

    fn dirty_editors(&self, cx: &App) -> Vec<Entity<EditorView>> {
        self.panes
            .panes()
            .iter()
            .flat_map(|pane| pane.read(cx).items().to_vec())
            .filter(|item| item.read(cx).is_dirty())
            .collect()
    }

    fn confirm_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dirty = self.dirty_editors(cx);
        let answer = window.prompt(
            PromptLevel::Warning,
            &{
                let n = dirty.len();
                crate::tr!(
                    "Несохранённых файлов: {n}. Сохранить перед закрытием?",
                    "{n} unsaved files. Save them before closing?",
                    "Незбережених файлів: {n}. Зберегти перед закриттям?"
                )
            },
            Some(t(
                "Если не сохранить, изменения будут потеряны.",
                "Your changes will be lost if you don't save them.",
            )),
            &[
                t("Сохранить все", "Save all"),
                t("Не сохранять", "Don't save"),
                t("Отмена", "Cancel"),
            ],
            cx,
        );
        cx.spawn_in(window, async move |_, cx| {
            let Ok(choice) = answer.await else { return };
            let _ = cx.update(|window, cx| match choice {
                0 => {
                    let saved = dirty
                        .iter()
                        .all(|e| e.update(cx, |e, cx| e.save_and_notify(cx)));
                    if saved {
                        window.remove_window();
                    }
                }
                1 => window.remove_window(),
                _ => {}
            });
        })
        .detach();
    }

    pub fn open_folder_path(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        match self
            .file_tree
            .update(cx, |tree, cx| tree.open_root(root, cx))
        {
            Ok(()) => {
                self.message = None;
                // a new folder shows its files, even with the tree or git panel up
                self.tree_open = true;
                if self.git_open {
                    self.git_open = false;
                    self.git_panel
                        .update(cx, |panel, cx| panel.set_visible(false, cx));
                }
                self.file_tree.focus_handle(cx).focus(window, cx);
                self.scan_vault(root.to_path_buf(), cx);
                let root = root.to_path_buf();
                self.git_panel
                    .update(cx, |panel, cx| panel.set_root(root, cx));
            }
            Err(err) => {
                self.message = {
                    let root = root.display();
                    Some(
                        crate::tr!(
                            "Не удалось открыть {root}: {err}",
                            "Couldn't open {root}: {err}",
                            "Не вдалося відкрити {root}: {err}"
                        )
                        .into(),
                    )
                }
            }
        }
        self.update_title_bar(cx);
        self.update_window_title(window, cx);
        cx.notify();
    }

    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // one tab per file: if it's open in any pane, go there
        for pane in self.panes.panes() {
            if let Some(ix) = pane.read(cx).item_for_path(&path, cx) {
                pane.update(cx, |pane, cx| pane.activate(ix, window, cx));
                self.active_pane = pane;
                return;
            }
        }

        let buffer = match Buffer::open(&path) {
            Ok(buffer) => buffer,
            Err(err) => {
                self.message = Some(format!("{}: {err}", path.display()).into());
                cx.notify();
                return;
            }
        };
        let editor = cx.new(|cx| EditorView::new(buffer, cx));
        self.active_pane
            .update(cx, |pane, cx| pane.add_item(editor, window, cx));
        self.message = None;
        self.file_tree.update(cx, |tree, cx| tree.reveal(&path, cx));
        self.update_window_title(window, cx);
        cx.notify();
    }

    /// Reads every note of the folder in the background.
    fn scan_vault(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.vault = None;
        let scan = cx.background_spawn(async move {
            let files = reicod_workspace::file_tree::project_files(&root, MAX_PROJECT_FILES);
            (Vault::scan(root.clone()), root, files)
        });
        self._vault_scan = Some(cx.spawn(async move |this, cx| {
            let (vault, root, files) = scan.await;
            let _ = this.update(cx, |this, cx| {
                this.vault = Some(vault);
                this.publish_note_names(cx);
                let files = std::sync::Arc::new(files);
                this.project = Some((root.clone(), files.clone()));
                cx.set_global(crate::editor_view::ProjectFiles { root, files });
                cx.notify();
            });
        }));
    }

    /// Hands the note names to editors for `[[` suggestions.
    fn publish_note_names(&self, cx: &mut Context<Self>) {
        let mut names: Vec<String> = self
            .vault
            .iter()
            .flat_map(|v| v.paths())
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();
        names.sort_unstable_by_key(|n| n.to_lowercase());
        names.dedup();
        cx.set_global(crate::editor_view::NoteNames(std::sync::Arc::new(names)));
    }

    /// Opens a file and puts the cursor on a 0-based line.
    pub fn open_file_at(
        &mut self,
        path: PathBuf,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_file(path, window, cx);
        if let Some(editor) = self.active_editor(cx) {
            editor.update(cx, |editor, cx| editor.go_to_line(line, window, cx));
            editor.read(cx).focus_handle(cx).focus(window, cx);
        }
    }

    /// Opens the note a `[[link]]` points to, creating it if there's none.
    pub fn follow_link(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.active_editor(cx).and_then(|e| e.read(cx).path()) else {
            return;
        };
        if let Some(link) = reicod_notes::code::code_link(target) {
            self.open_code_link(link, &from, window, cx);
            return;
        }
        // `[[Note#Heading]]` opens the note
        let target = target.split('#').next().unwrap_or(target).trim();
        let resolved = self.vault.as_ref().and_then(|v| v.resolve(target, &from));
        let path = match resolved {
            Some(path) => path,
            None => {
                let path = match &self.vault {
                    Some(vault) => vault.path_for_new(target, &from),
                    None => from
                        .parent()
                        .unwrap_or(Path::new("."))
                        .join(format!("{target}.md")),
                };
                if !path.exists() {
                    let title = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let text = format!("# {title}\n\n");
                    let created = path
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|_| std::fs::write(&path, &text));
                    if let Err(err) = created {
                        self.message = Some(format!("{}: {err}", path.display()).into());
                        cx.notify();
                        return;
                    }
                    if let Some(vault) = &mut self.vault {
                        vault.update(path.clone(), &text);
                    }
                    self.publish_note_names(cx);
                    self.file_tree.update(cx, |tree, cx| tree.refresh(cx));
                }
                path
            }
        };
        self.open_file(path, window, cx);
    }

    /// The file a code link from the note `from` points to.
    fn resolve_code(&self, path: &str, from: &Path) -> Option<PathBuf> {
        let note_dir = from.parent().unwrap_or(Path::new("."));
        match &self.project {
            Some((root, files)) => reicod_notes::code::resolve(path, root, note_dir, files),
            None => reicod_notes::code::resolve(path, note_dir, note_dir, &[]),
        }
    }

    /// `[[src/main.rs#run]]`: opens the file on the symbol or the line.
    fn open_code_link(
        &mut self,
        link: reicod_notes::code::CodeLink,
        from: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use reicod_notes::code::Anchor;
        let Some(path) = self.resolve_code(&link.path, from) else {
            self.message = Some(
                crate::tr!(
                    "Нет такого файла: {}",
                    "No such file: {}",
                    "Немає такого файлу: {}",
                    link.path
                )
                .into(),
            );
            cx.notify();
            return;
        };
        let line = match &link.anchor {
            Anchor::File => None,
            Anchor::Line(line) => Some(*line),
            Anchor::Symbol(symbol) => {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let line = reicod_notes::code::find_symbol(&text, symbol);
                if line.is_none() {
                    self.message = Some(
                        crate::tr!(
                            "«{}» не найдено в файле",
                            "“{}” isn't in the file",
                            "«{}» не знайдено у файлі",
                            symbol
                        )
                        .into(),
                    );
                }
                line
            }
        };
        match line {
            Some(line) => self.open_file_at(path, line, window, cx),
            None => self.open_file(path, window, cx),
        }
        cx.notify();
    }

    /// Whether `[[name]]` from `from` points at a note (or a code file) that exists.
    pub fn resolve_note(&self, name: &str, from: &Path) -> bool {
        if let Some(link) = reicod_notes::code::code_link(name) {
            let note_dir = from.parent().unwrap_or(Path::new("."));
            return match &self.project {
                Some((root, files)) => {
                    reicod_notes::code::resolve(&link.path, root, note_dir, files).is_some()
                }
                None => reicod_notes::code::resolve(&link.path, note_dir, note_dir, &[]).is_some(),
            };
        }
        let name = name.split('#').next().unwrap_or(name).trim();
        match &self.vault {
            Some(vault) => vault.resolve(name, from).is_some(),
            // not indexed yet: don't paint everything as missing
            None => true,
        }
    }

    /// F5: start, or continue when paused.
    fn start_debugging(&mut self, _: &StartDebugging, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_open = true;
        let panel = self.debug_panel.clone();
        if panel.read(cx).is_stopped() {
            panel.update(cx, |p, cx| p.command("continue", cx));
        } else if !panel.read(cx).is_active() {
            let file = self.active_editor(cx).and_then(|e| e.read(cx).path());
            let root = self.file_tree.read(cx).root_path().or_else(|| {
                file.as_ref()
                    .and_then(|f| f.parent())
                    .map(Path::to_path_buf)
            });
            match root {
                Some(root) => panel.update(cx, |p, cx| p.start(root, file, cx)),
                None => {
                    self.message = Some(
                        t(
                            "Сначала откройте папку (Ctrl+O)",
                            "Open a folder first (Ctrl+O)",
                        )
                        .into(),
                    );
                }
            }
        }
        cx.notify();
    }

    fn stop_debugging(&mut self, _: &StopDebugging, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_panel.update(cx, |p, cx| p.stop(cx));
    }

    fn pause_debugging(&mut self, _: &PauseDebugging, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_panel.update(cx, |p, cx| p.command("pause", cx));
    }

    fn step_over(&mut self, _: &StepOver, _: &mut Window, cx: &mut Context<Self>) {
        self.step("next", cx);
    }

    fn step_into(&mut self, _: &StepInto, _: &mut Window, cx: &mut Context<Self>) {
        self.step("stepIn", cx);
    }

    fn step_out(&mut self, _: &StepOut, _: &mut Window, cx: &mut Context<Self>) {
        self.step("stepOut", cx);
    }

    fn step(&mut self, command: &'static str, cx: &mut Context<Self>) {
        if self.debug_panel.read(cx).is_stopped() {
            self.debug_panel.update(cx, |p, cx| p.command(command, cx));
        }
    }

    fn toggle_debug_panel(&mut self, _: &ToggleDebugPanel, _: &mut Window, cx: &mut Context<Self>) {
        self.debug_open = !self.debug_open;
        cx.notify();
    }

    fn toggle_file_tree(
        &mut self,
        _: &ToggleFileTree,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.git_open {
            // the files take the git panel's place
            self.git_open = false;
            self.git_panel
                .update(cx, |panel, cx| panel.set_visible(false, cx));
            self.tree_open = true;
        } else {
            self.tree_open = !self.tree_open;
        }
        if self.tree_open {
            self.file_tree.focus_handle(cx).focus(window, cx);
        } else if let Some(editor) = self.active_editor(cx) {
            editor.read(cx).focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    /// Ctrl+Shift+G: the git panel in the sidebar, the commit message focused.
    fn toggle_git_panel(
        &mut self,
        _: &ToggleGitPanel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.git_open = !self.git_open;
        let open = self.git_open;
        self.git_panel
            .update(cx, |panel, cx| panel.set_visible(open, cx));
        if open {
            self.git_panel
                .update(cx, |panel, cx| panel.focus_message(window, cx));
        } else if let Some(editor) = self.active_editor(cx) {
            editor.read(cx).focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn toggle_preview(&mut self, _: &TogglePreview, _: &mut Window, cx: &mut Context<Self>) {
        self.preview_open = !self.preview_open;
        cx.notify();
    }

    fn toggle_notes_panel(&mut self, _: &ToggleNotesPanel, _: &mut Window, cx: &mut Context<Self>) {
        self.notes_open = !self.notes_open;
        cx.notify();
    }

    /// "Untitled.md" in the folder's root (or "Untitled 2.md" …).
    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.file_tree.read(cx).root_path() else {
            self.message = Some(
                t(
                    "Сначала откройте папку (Ctrl+O)",
                    "Open a folder first (Ctrl+O)",
                )
                .into(),
            );
            cx.notify();
            return;
        };
        let base = t("Без названия", "Untitled");
        let path = (1..)
            .map(|n| {
                if n == 1 {
                    root.join(format!("{base}.md"))
                } else {
                    root.join(format!("{base} {n}.md"))
                }
            })
            .find(|p| !p.exists())
            .expect("a free name");
        let text = format!(
            "# {}\n\n",
            path.file_stem().unwrap_or_default().to_string_lossy()
        );
        if let Err(err) = std::fs::write(&path, &text) {
            self.message = Some(format!("{}: {err}", path.display()).into());
            cx.notify();
            return;
        }
        if let Some(vault) = &mut self.vault {
            vault.update(path.clone(), &text);
        }
        self.publish_note_names(cx);
        self.file_tree.update(cx, |tree, cx| tree.refresh(cx));
        let lines = text.lines().count();
        self.open_file_at(path, lines, window, cx);
    }

    fn search_tags(&mut self, _: &SearchTags, window: &mut Window, cx: &mut Context<Self>) {
        let Some(vault) = &self.vault else {
            self.message = Some(t("Заметки ещё читаются…", "Still reading notes…").into());
            cx.notify();
            return;
        };
        let tags = vault.tags();
        if tags.is_empty() {
            self.message =
                Some(t("В заметках пока нет #тегов", "No #tags in the notes yet").into());
            cx.notify();
            return;
        }
        let items = tags
            .iter()
            .map(|(tag, notes)| PickerItem {
                label: format!("#{tag}").into(),
                detail: None,
                hint: Some(notes.len().to_string().into()),
            })
            .collect();
        let names = tags.into_keys().collect();
        self.show_modal(t("Тег…", "Tag…"), items, ModalKind::Tags(names), window, cx);
    }

    pub fn show_notes_with_tag(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(vault) = &self.vault else { return };
        let notes = vault.tags().remove(tag).unwrap_or_default();
        let root = vault.root().to_path_buf();
        let items = notes
            .iter()
            .map(|path| PickerItem {
                label: path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .into(),
                detail: path
                    .strip_prefix(&root)
                    .ok()
                    .and_then(|p| p.parent())
                    .map(|p| p.display().to_string())
                    .filter(|p| !p.is_empty())
                    .map(Into::into),
                hint: None,
            })
            .collect();
        self.show_modal(
            &format!("#{tag}"),
            items,
            ModalKind::Notes(notes),
            window,
            cx,
        );
    }

    fn update_title_bar(&self, cx: &mut Context<Self>) {
        let tree = self.file_tree.read(cx);
        let project = tree.root_name();
        let root = tree.root_path();
        let branch = root
            .as_ref()
            .and_then(|root| reicod_workspace::git::current_branch(root))
            .map(SharedString::from);
        let worktree = root
            .as_ref()
            .and_then(|root| reicod_workspace::git::linked_worktree_name(root))
            .map(SharedString::from);
        self.title_bar
            .update(cx, |bar, cx| bar.set_project(project, branch, worktree, cx));
    }

    /// The OS window title (taskbar, Alt+Tab): "file ● — project — ReiCod".
    /// What Discord Rich Presence may show.
    fn discord_info(&self, cx: &App) -> crate::discord::Info {
        let mut info = crate::discord::Info {
            root: self.file_tree.read(cx).root_path(),
            ..Default::default()
        };
        if let Some(editor) = self.active_editor(cx) {
            let editor = editor.read(cx);
            let (line, column) = editor.state().cursor_point();
            info.file = editor.path();
            info.language = editor.language_name().map(str::to_owned);
            info.line = line + 1;
            info.column = column + 1;
            info.lines = editor.state().buffer().len_lines();
        }
        info
    }

    fn update_window_title(&self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.active_editor(cx).and_then(|e| e.read(cx).path());
        self.file_tree
            .update(cx, |tree, cx| tree.set_open_file(open, cx));
        let mut parts = Vec::new();
        if let Some(editor) = self.active_editor(cx) {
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
            prompt: Some(t("Открыть папку", "Open folder").into()),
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
            self.message = Some(t("Не найдена папка настроек", "Settings folder not found").into());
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
        self.tree_open = true;
        self.file_tree.focus_handle(cx).focus(window, cx);
    }

    fn focus_editor(&mut self, _: &FocusEditor, window: &mut Window, cx: &mut Context<Self>) {
        self.active_pane.read(cx).focus_target(cx).focus(window, cx);
    }

    fn refresh_file_tree(&mut self, _: &RefreshFileTree, _: &mut Window, cx: &mut Context<Self>) {
        self.file_tree.update(cx, |tree, cx| tree.refresh(cx));
        self.update_title_bar(cx);
    }

    fn close_menu(&mut self, _: &title_bar::CloseMenu, _: &mut Window, cx: &mut Context<Self>) {
        self.title_bar.update(cx, |bar, cx| bar.close_menu(cx));
    }

    fn render_status_bar(&self, window: &Window, cx: &App) -> impl IntoElement {
        let theme = theme(cx);
        let show = &crate::settings::get(cx).layout;
        let mut left = div().flex().items_center().gap_3();
        let mut right = div().flex().items_center().gap_3();

        // icon buttons at both ends, like Zed's
        let button = |id: &'static str,
                      icon: &'static str,
                      tip: &'static str,
                      action: Box<dyn Action>,
                      on: bool| {
            let keys = window
                .highest_precedence_binding_for_action(action.as_ref())
                .map(|b| crate::keymap::binding_label(&b));
            div()
                .id(id)
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .cursor_pointer()
                .hover(|el| el.bg(theme.element_hover))
                .when(on, |el| el.bg(theme.element_selected))
                .child(gpui::svg().path(icon).size(px(14.)).text_color(if on {
                    theme.text_accent
                } else {
                    theme.text_muted
                }))
                .tooltip(crate::tooltip::Tooltip::text(tip, keys))
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        };
        let is_note = self
            .active_editor(cx)
            .and_then(|e| e.read(cx).path())
            .is_some_and(|p| reicod_notes::is_note(&p));
        let start = div()
            .flex()
            .items_center()
            .gap_0p5()
            .child(button(
                "sb-tree",
                "icons/panel-left.svg",
                t("Дерево файлов", "File tree"),
                Box::new(ToggleFileTree),
                self.tree_open && !self.git_open,
            ))
            .child(button(
                "sb-git",
                "icons/git.svg",
                t("Git-панель", "Git panel"),
                Box::new(ToggleGitPanel),
                self.git_open,
            ))
            .child(button(
                "sb-search",
                "icons/search.svg",
                t("Поиск по проекту", "Search the project"),
                Box::new(SearchProject),
                false,
            ))
            .child(button(
                "sb-commands",
                "icons/list.svg",
                t("Все команды", "All commands"),
                Box::new(ToggleCommandPalette),
                false,
            ));
        let mut end = div().flex().items_center().gap_0p5();
        if is_note {
            end = end
                .child(button(
                    "sb-preview",
                    "icons/eye.svg",
                    t("Предпросмотр", "Preview"),
                    Box::new(TogglePreview),
                    self.preview_open,
                ))
                .child(button(
                    "sb-notes",
                    "icons/panel-right.svg",
                    t("Панель заметки", "Note panel"),
                    Box::new(ToggleNotesPanel),
                    self.notes_open,
                ));
        }
        end = end.child(button(
            "sb-debug",
            "icons/bug.svg",
            t("Отладка", "Debugger"),
            Box::new(ToggleDebugPanel),
            self.debug_open,
        ));
        end = end.child(button(
            "sb-terminal",
            "icons/terminal.svg",
            t("Терминал", "Terminal"),
            Box::new(ShowHideTerminal),
            self.terminal_open,
        ));

        if let Some(editor) = self.active_editor(cx) {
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
                left = left.child(
                    div()
                        .text_color(theme.text_accent)
                        .child(t("● изменён", "● modified")),
                );
            }

            let (line, col) = state.cursor_point();
            let selected = state.selection().range().len();
            let (line, col) = (line + 1, col + 1);
            let mut position = crate::tr!(
                "Стр {line}, Кол {col}",
                "Ln {line}, Col {col}",
                "Рядок {line}, Ст {col}"
            );
            if selected > 0 {
                position.push_str(&crate::tr!(
                    " (выделено {selected})",
                    " ({selected} selected)",
                    " (виділено {selected})"
                ));
            }
            let line_ending = match state.buffer().line_ending() {
                LineEnding::Lf => "LF",
                LineEnding::CrLf => "CRLF",
            };
            right = right
                .when(show.cursor_position, |el| el.child(position))
                .when(show.line_endings, |el| el.child(line_ending))
                .when(show.encoding, |el| el.child("UTF-8"))
                .when(show.language, |el| {
                    el.child(
                        editor
                            .language_name()
                            .unwrap_or(t("Текст", "Plain text"))
                            .to_owned(),
                    )
                });
        }
        for error in crate::settings::errors(cx) {
            left = left.child(div().text_color(theme.error).child(error.clone()));
        }

        div()
            .h(px(26.))
            .flex_none()
            .px_1()
            .flex()
            .items_center()
            .justify_between()
            .bg(theme.status_bar_background)
            .border_t_1()
            .border_color(theme.border)
            .text_color(theme.text_muted)
            .text_xs()
            .gap_3()
            // a long path gives way to the cursor position, not the other way round
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(start)
                    .child(left),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(right)
                    .child(end),
            )
    }

    fn show_modal(
        &mut self,
        placeholder: &str,
        items: Vec<PickerItem>,
        kind: ModalKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let restore_focus = match self.modal.take() {
            Some(old) => old.restore_focus,
            None => window.focused(cx),
        };
        let picker = cx.new(|cx| Picker::new(placeholder, items, cx));
        let subscription =
            cx.subscribe_in(&picker, window, |this, _, event, window, cx| match event {
                PickerEvent::Confirmed(ix) => this.confirm_modal(*ix, window, cx),
                PickerEvent::Dismissed => {
                    this.dismissed_at = Some(std::time::Instant::now());
                    this.close_modal(window, cx);
                }
            });
        picker.focus_handle(cx).focus(window, cx);
        self.modal = Some(Modal {
            picker,
            kind,
            restore_focus,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Modal> {
        let modal = self.modal.take()?;
        match &modal.restore_focus {
            Some(focus) => focus.focus(window, cx),
            None => self.active_pane.read(cx).focus_target(cx).focus(window, cx),
        }
        cx.notify();
        Some(modal)
    }

    fn confirm_modal(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.close_modal(window, cx) else {
            return;
        };
        match modal.kind {
            ModalKind::Commands(actions) => {
                // run it where the focus was before the palette opened
                let action = actions[ix].boxed_clone();
                window.defer(cx, move |window, cx| window.dispatch_action(action, cx));
            }
            ModalKind::Files { root, files } => self.open_file(root.join(&files[ix]), window, cx),
            ModalKind::Tags(tags) => {
                let tag = tags[ix].clone();
                let this = cx.weak_entity();
                window.defer(cx, {
                    move |window, cx| {
                        let _ =
                            this.update(cx, |this, cx| this.show_notes_with_tag(&tag, window, cx));
                    }
                });
            }
            ModalKind::Notes(notes) => self.open_file(notes[ix].clone(), window, cx),
        }
    }

    fn toggle_command_palette(
        &mut self,
        _: &ToggleCommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.modal,
            Some(Modal {
                kind: ModalKind::Commands(_),
                ..
            })
        ) {
            self.close_modal(window, cx);
            return;
        }
        if self.modal.is_none() && self.just_dismissed() {
            return;
        }
        let focus = match &self.modal {
            Some(modal) => modal.restore_focus.clone(),
            None => window.focused(cx),
        };
        let (names, actions): (Vec<_>, Vec<_>) = commands().into_iter().unzip();
        let items = names
            .into_iter()
            .zip(&actions)
            .map(|(name, action)| PickerItem {
                label: name.into(),
                detail: None,
                hint: focus
                    .as_ref()
                    .and_then(|f| {
                        window.highest_precedence_binding_for_action_in(action.as_ref(), f)
                    })
                    .map(|binding| crate::keymap::binding_label(&binding).into()),
            })
            .collect();
        self.show_modal(
            t("Команда…", "Command…"),
            items,
            ModalKind::Commands(actions),
            window,
            cx,
        );
    }

    /// Ctrl+Shift+F: search every file, starting from the selected text.
    fn search_project(&mut self, _: &SearchProject, window: &mut Window, cx: &mut Context<Self>) {
        if self.project_search.is_some() {
            self.close_project_search(window, cx);
            return;
        }
        if self.just_dismissed() {
            return;
        }
        let Some(root) = self.file_tree.read(cx).root_path() else {
            self.message = Some(
                t(
                    "Сначала откройте папку (Ctrl+O)",
                    "Open a folder first (Ctrl+O)",
                )
                .into(),
            );
            cx.notify();
            return;
        };
        let query = self
            .active_editor(cx)
            .map(|e| e.read(cx).state().selected_text())
            .filter(|s| !s.contains('\n'))
            .unwrap_or_default();
        let restore_focus = window.focused(cx);
        let files = match &self.project {
            Some((project_root, files)) if *project_root == root => Some(files.clone()),
            _ => None,
        };
        let open = move |this: &mut Self,
                         files: std::sync::Arc<Vec<String>>,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            let search = cx.new(|cx| {
                crate::project_search::ProjectSearch::new(root.clone(), files, &query, cx)
            });
            let subscription = cx.subscribe_in(&search, window, |this, _, event, window, cx| {
                use crate::project_search::ProjectSearchEvent;
                match event {
                    ProjectSearchEvent::Open { path, line } => {
                        let (path, line) = (path.clone(), *line);
                        this.project_search = None;
                        this.open_file_at(path, line, window, cx);
                        cx.notify();
                    }
                    ProjectSearchEvent::Dismissed => {
                        this.dismissed_at = Some(std::time::Instant::now());
                        this.close_project_search(window, cx)
                    }
                }
            });
            search.read(cx).focus_handle(cx).focus(window, cx);
            this.project_search = Some((search, restore_focus.clone(), subscription));
            cx.notify();
        };
        match files {
            Some(files) => open(self, files, window, cx),
            None => {
                // the folder hasn't been listed yet
                let walk_root = self.file_tree.read(cx).root_path().unwrap_or_default();
                let files = cx.background_spawn(async move {
                    reicod_workspace::file_tree::project_files(&walk_root, MAX_PROJECT_FILES)
                });
                cx.spawn_in(window, async move |this, cx| {
                    let files = std::sync::Arc::new(files.await);
                    let _ = this.update_in(cx, |this, window, cx| open(this, files, window, cx));
                })
                .detach();
            }
        }
    }

    /// True right after a click outside closed a popup: that click was meant to close it.
    fn just_dismissed(&self) -> bool {
        self.dismissed_at
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(400))
    }

    fn close_project_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, restore, _)) = self.project_search.take() {
            match restore {
                Some(focus) => focus.focus(window, cx),
                None => self.active_pane.read(cx).focus_target(cx).focus(window, cx),
            }
            cx.notify();
        }
    }

    fn toggle_file_finder(
        &mut self,
        _: &ToggleFileFinder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.modal,
            Some(Modal {
                kind: ModalKind::Files { .. },
                ..
            })
        ) {
            self.close_modal(window, cx);
            return;
        }
        let Some(root) = self.file_tree.read(cx).root_path() else {
            self.message = Some(
                t(
                    "Сначала откройте папку (Ctrl+O)",
                    "Open a folder first (Ctrl+O)",
                )
                .into(),
            );
            cx.notify();
            return;
        };
        let walk_root = root.clone();
        let files = cx.background_spawn(async move {
            reicod_workspace::file_tree::project_files(&walk_root, MAX_PROJECT_FILES)
        });
        cx.spawn_in(window, async move |this, cx| {
            let files = files.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let items = files
                    .iter()
                    .map(|path| PickerItem {
                        label: path.clone().into(),
                        detail: None,
                        hint: None,
                    })
                    .collect();
                this.show_modal(
                    t("Имя файла…", "File name…"),
                    items,
                    ModalKind::Files { root, files },
                    window,
                    cx,
                );
            });
        })
        .detach();
    }

    fn about(&mut self, _: &About, window: &mut Window, cx: &mut Context<Self>) {
        open_settings_page(crate::settings_window::ABOUT_PAGE, window, cx);
    }

    fn open_keymap_settings(
        &mut self,
        _: &OpenKeymapSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        open_settings_page(crate::settings_window::KEYMAP_PAGE, window, cx);
    }

    fn open_extensions(&mut self, _: &OpenExtensions, window: &mut Window, cx: &mut Context<Self>) {
        open_settings_page(crate::settings_window::EXTENSIONS_PAGE, window, cx);
    }

    fn check_for_updates(
        &mut self,
        _: &CheckForUpdates,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        crate::updater::updater(cx).update(cx, |u, cx| u.check_now(cx));
        open_settings_page(crate::settings_window::ABOUT_PAGE, window, cx);
    }

    fn sign_in(&mut self, _: &SignIn, _: &mut Window, cx: &mut Context<Self>) {
        crate::account::account(cx).update(cx, |account, cx| account.sign_in(cx));
    }

    /// The site signs in with GitHub on its own and shows whoever is signed in there.
    /// Puts the open note on the website as a secret gist and copies its address.
    fn publish_note(&mut self, _: &PublishNote, _: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.active_editor(cx) else {
            return;
        };
        let Some(path) = editor.read(cx).path().filter(|p| reicod_notes::is_note(p)) else {
            self.message = Some(t("Откройте заметку (.md)", "Open a note (.md) first").into());
            cx.notify();
            return;
        };
        let text = editor.read(cx).state().text();
        self.message = Some(t("Публикуем…", "Publishing…").into());
        cx.notify();
        let task = crate::sync::publish_note(path, text, cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.message = Some(match result {
                    Ok(url) => {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(url.clone()));
                        cx.open_url(&url);
                        t(
                            "Заметка на сайте, ссылка скопирована",
                            "The note is on the website, link copied",
                        )
                        .into()
                    }
                    Err(err) => err.into(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn unpublish_note(&mut self, _: &UnpublishNote, _: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.active_editor(cx).and_then(|e| e.read(cx).path()) else {
            return;
        };
        let task = crate::sync::unpublish_note(path, cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.message = Some(match result {
                    Ok(()) => t("Заметка убрана с сайта", "The note is off the website").into(),
                    Err(err) => err.into(),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn notes_folder_open(&self, cx: &App) -> bool {
        let root = self.file_tree.read(cx).root_path();
        root.is_some_and(|root| {
            crate::sync::notes_folder(cx).is_some_and(|folder| {
                crate::sync::is_in_notes_folder(&root, cx)
                    && crate::sync::is_in_notes_folder(&folder, cx)
                    && root.components().count() == folder.components().count()
            })
        })
    }

    /// The notes folder, synced with the account's `reicod-notes` repository.
    pub fn open_my_notes(&mut self, _: &OpenMyNotes, window: &mut Window, cx: &mut Context<Self>) {
        if crate::account::account(cx).read(cx).session().is_none() {
            self.message = Some(
                t(
                    "Войдите через GitHub: заметки хранятся в вашем приватном репозитории",
                    "Sign in with GitHub: the notes live in your private repository",
                )
                .into(),
            );
            cx.notify();
            return;
        }
        let Some(folder) = crate::sync::notes_folder(cx) else {
            return;
        };
        let _ = std::fs::create_dir_all(&folder);
        self.open_folder_path(&folder, window, cx);
        self.schedule_notes_sync(std::time::Duration::ZERO, window, cx);
    }

    fn sync_notes_now(&mut self, _: &SyncNotes, window: &mut Window, cx: &mut Context<Self>) {
        self.schedule_notes_sync(std::time::Duration::ZERO, window, cx);
    }

    /// Syncs the notes folder after `delay`; a newer call replaces a waiting one.
    fn schedule_notes_sync(
        &mut self,
        delay: std::time::Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if crate::account::account(cx).read(cx).session().is_none() {
            return;
        }
        self.notes_sync = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let Ok(task) = this.update(cx, |this, cx| {
                this.message = Some(t("Синхронизируем заметки…", "Syncing notes…").into());
                cx.notify();
                crate::sync::sync_notes(cx)
            }) else {
                return;
            };
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                use reicod_workspace::notes_sync::Outcome;
                this.notes_synced = Some(std::time::Instant::now());
                this.message = Some(match result {
                    Ok(Outcome::UpToDate) => {
                        t("Заметки синхронизированы", "Notes are in sync").into()
                    }
                    Ok(Outcome::Synced { pulled, .. }) => {
                        if pulled && this.notes_folder_open(cx) {
                            this.reload_from_disk(window, cx);
                            if let Some(root) = this.file_tree.read(cx).root_path() {
                                this.scan_vault(root, cx);
                            }
                        }
                        t("Заметки синхронизированы", "Notes are in sync").into()
                    }
                    Ok(Outcome::Conflicts(files)) => {
                        let files = files.join(", ");
                        if !this.git_open && this.notes_folder_open(cx) {
                            this.toggle_git_panel(&ToggleGitPanel, window, cx);
                        }
                        crate::tr!(
                            "Конфликт в заметках: {files}. Решите его в Git-панели.",
                            "Notes conflict: {files}. Settle it in the git panel.",
                            "Конфлікт у нотатках: {files}. Розв'яжіть його в Git-панелі."
                        )
                        .into()
                    }
                    Err(err) => crate::tr!(
                        "Заметки не синхронизировались: {err}",
                        "Notes didn't sync: {err}",
                        "Нотатки не синхронізувалися: {err}"
                    )
                    .into(),
                });
                cx.notify();
            });
        }));
    }

    fn open_web_profile(&mut self, _: &OpenWebProfile, _: &mut Window, cx: &mut Context<Self>) {
        let login = crate::account::account(cx)
            .read(cx)
            .session()
            .map(|(_, login, _)| login);
        let url = match login {
            Some(login) => format!("https://senzukisu.github.io/reicod/profile.html?u={login}"),
            None => "https://senzukisu.github.io/reicod/profile.html".to_owned(),
        };
        cx.open_url(&url);
    }

    fn sign_out(&mut self, _: &SignOut, _: &mut Window, cx: &mut Context<Self>) {
        crate::account::account(cx).update(cx, |account, cx| account.sign_out(cx));
    }

    fn open_docs(&mut self, _: &OpenDocs, _: &mut Window, cx: &mut Context<Self>) {
        let docs = if crate::i18n::is_ru() {
            "/blob/main/docs/ru/README.md"
        } else {
            "#readme"
        };
        cx.open_url(&format!("{REPO_URL}{docs}"));
    }

    fn open_keymap_docs(&mut self, _: &OpenKeymapDocs, _: &mut Window, cx: &mut Context<Self>) {
        let docs = if crate::i18n::is_ru() {
            "docs/ru/keymap.md"
        } else {
            "docs/keymap.md"
        };
        cx.open_url(&format!("{REPO_URL}/blob/main/{docs}"));
    }

    fn open_changelog(&mut self, _: &OpenChangelog, _: &mut Window, cx: &mut Context<Self>) {
        crate::whats_new::open(cx);
    }

    fn report_issue(&mut self, _: &ReportIssue, _: &mut Window, cx: &mut Context<Self>) {
        cx.open_url(&format!("{REPO_URL}/issues/new"));
    }

    fn switch_branch(&mut self, _: &SwitchBranch, window: &mut Window, cx: &mut Context<Self>) {
        self.open_git_picker(GitMode::Branches, window, cx);
    }

    fn switch_worktree(&mut self, _: &SwitchWorktree, window: &mut Window, cx: &mut Context<Self>) {
        self.open_git_picker(GitMode::Worktrees, window, cx);
    }

    fn open_git_picker(&mut self, mode: GitMode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.file_tree.read(cx).root_path() else {
            self.message = Some(
                t(
                    "Сначала откройте папку (Ctrl+O)",
                    "Open a folder first (Ctrl+O)",
                )
                .into(),
            );
            cx.notify();
            return;
        };
        let restore = self
            .git_picker
            .take()
            .and_then(|(_, f, _)| f)
            .or_else(|| window.focused(cx));
        let picker = cx.new(|cx| GitPicker::new(root, mode, cx));
        let subscription = cx.subscribe_in(&picker, window, |this, _, event, window, cx| {
            let event_message = match event {
                GitPickerEvent::Dismissed => None,
                GitPickerEvent::Changed(message) => {
                    this.reload_from_disk(window, cx);
                    Some(message.clone())
                }
                GitPickerEvent::OpenWorktree(path) => {
                    let path = path.clone();
                    this.close_git_picker(window, cx);
                    this.open_folder_path(&path, window, cx);
                    return;
                }
                GitPickerEvent::Failed(err) => {
                    Some(crate::tr!("git: {err}", "git: {err}", "git: {err}"))
                }
            };
            this.close_git_picker(window, cx);
            if let Some(message) = event_message {
                this.message = Some(message.into());
            }
            this.update_title_bar(cx);
            cx.notify();
        });
        picker.focus_handle(cx).focus(window, cx);
        self.git_picker = Some((picker, restore, subscription));
        cx.notify();
    }

    fn close_git_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, restore, _)) = self.git_picker.take() {
            match restore {
                Some(focus) => focus.focus(window, cx),
                None => self.active_pane.read(cx).focus_target(cx).focus(window, cx),
            }
            cx.notify();
        }
    }

    /// After a branch switch: re-read the tree and every open file without unsaved changes.
    fn reload_from_disk(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.file_tree.update(cx, |tree, cx| tree.refresh(cx));
        for pane in self.panes.panes() {
            for item in pane.read(cx).items().to_vec() {
                item.update(cx, |editor, cx| editor.reload_if_clean(cx));
            }
        }
    }

    fn toggle_terminal(&mut self, _: &ToggleTerminal, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.terminal_panel.clone();
        if self.terminal_open && panel.read(cx).contains_focus(window, cx) {
            self.terminal_open = false;
            self.active_pane.read(cx).focus_target(cx).focus(window, cx);
        } else {
            self.terminal_open = true;
            if panel.read(cx).is_empty() {
                let cwd = self.file_tree.read(cx).root_path();
                panel.update(cx, |panel, cx| panel.add_terminal(cwd, window, cx));
            } else {
                panel.read(cx).focus_target(cx).focus(window, cx);
            }
        }
        cx.notify();
    }

    /// The terminal button in the status bar: open, or close when it's open.
    fn show_hide_terminal(
        &mut self,
        _: &ShowHideTerminal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.terminal_open {
            self.terminal_open = false;
            self.active_pane.read(cx).focus_target(cx).focus(window, cx);
            cx.notify();
        } else {
            self.toggle_terminal(&ToggleTerminal, window, cx);
        }
    }

    fn new_terminal(&mut self, _: &NewTerminal, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal_open = true;
        let cwd = self.file_tree.read(cx).root_path();
        self.terminal_panel
            .update(cx, |panel, cx| panel.add_terminal(cwd, window, cx));
        cx.notify();
    }

    fn render_member(&self, member: &Member<Entity<Pane>>, cx: &App) -> AnyElement {
        let theme = theme(cx);
        match member {
            Member::Pane(pane) => div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .size_full()
                .child(pane.clone())
                .into_any_element(),
            Member::Split { axis, members } => {
                let mut row = div().flex_1().min_w_0().min_h_0().size_full().flex();
                if *axis == SplitAxis::Vertical {
                    row = row.flex_col();
                }
                for (ix, member) in members.iter().enumerate() {
                    if ix > 0 {
                        let line = div().flex_none().bg(theme.border);
                        row = row.child(match axis {
                            SplitAxis::Horizontal => line.w(px(1.)).h_full(),
                            SplitAxis::Vertical => line.h(px(1.)).w_full(),
                        });
                    }
                    row = row.child(self.render_member(member, cx));
                }
                row.into_any_element()
            }
        }
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::discord::update(self.discord_info(cx), cx);
        let theme = theme(cx).clone();
        // which of the split panes gets the accent on its tab
        for pane in self.panes.panes() {
            let current = pane == self.active_pane;
            pane.update(cx, |pane, _| pane.set_current(current));
        }
        let editor_area = self.render_member(self.panes.root(), cx);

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
            .on_action(cx.listener(Self::toggle_command_palette))
            .on_action(cx.listener(Self::toggle_file_finder))
            .on_action(cx.listener(Self::toggle_terminal))
            .on_action(cx.listener(Self::show_hide_terminal))
            .on_action(cx.listener(Self::new_terminal))
            .on_action(cx.listener(Self::about))
            .on_action(cx.listener(Self::open_keymap_settings))
            .on_action(cx.listener(Self::open_extensions))
            .on_action(cx.listener(Self::sign_in))
            .on_action(cx.listener(Self::check_for_updates))
            .on_action(cx.listener(Self::sign_out))
            .on_action(cx.listener(Self::open_docs))
            .on_action(cx.listener(Self::open_keymap_docs))
            .on_action(cx.listener(Self::open_changelog))
            .on_action(cx.listener(Self::report_issue))
            .on_action(cx.listener(Self::switch_branch))
            .on_action(cx.listener(Self::switch_worktree))
            .on_action(cx.listener(Self::toggle_notes_panel))
            .on_action(cx.listener(Self::search_project))
            .on_action(cx.listener(Self::toggle_preview))
            .on_action(cx.listener(Self::toggle_file_tree))
            .on_action(cx.listener(Self::toggle_git_panel))
            .on_action(cx.listener(Self::publish_note))
            .on_action(cx.listener(Self::unpublish_note))
            .on_action(cx.listener(Self::open_my_notes))
            .on_action(cx.listener(Self::sync_notes_now))
            .on_action(cx.listener(Self::start_debugging))
            .on_action(cx.listener(Self::stop_debugging))
            .on_action(cx.listener(Self::pause_debugging))
            .on_action(cx.listener(Self::step_over))
            .on_action(cx.listener(Self::step_into))
            .on_action(cx.listener(Self::step_out))
            .on_action(cx.listener(Self::toggle_debug_panel))
            .on_action(cx.listener(Self::open_web_profile))
            .on_action(cx.listener(Self::new_note))
            .on_action(cx.listener(Self::search_tags))
            .relative()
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
                    .when(self.git_open, |el| {
                        el.child(crate::anim::appear(
                            div()
                                .w(px(300.))
                                .flex_none()
                                .h_full()
                                .border_r_1()
                                .border_color(theme.border)
                                .child(self.git_panel.clone()),
                            "git-panel-open",
                        ))
                    })
                    .when(self.tree_open && !self.git_open, |el| {
                        el.child(
                            div()
                                .w(px(260.))
                                .flex_none()
                                .h_full()
                                .border_r_1()
                                .border_color(theme.border)
                                .child(self.file_tree.clone()),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .flex()
                                    .child(div().flex_1().min_w_0().flex().child(editor_area))
                                    .children(self.render_preview(cx))
                                    .children(self.render_notes_panel(cx)),
                            )
                            .when(self.debug_open, |el| {
                                el.child(crate::anim::grow(
                                    div()
                                        .h(px(crate::debugger::DEFAULT_HEIGHT))
                                        .flex_none()
                                        .overflow_hidden()
                                        .border_t_1()
                                        .border_color(theme.border)
                                        .child(self.debug_panel.clone()),
                                    "debug-panel-open",
                                    crate::debugger::DEFAULT_HEIGHT,
                                ))
                            })
                            .when(self.terminal_open, |el| {
                                el.child(crate::anim::grow(
                                    div()
                                        .h(px(terminal_panel::DEFAULT_HEIGHT))
                                        .flex_none()
                                        .overflow_hidden()
                                        .child(self.terminal_panel.clone()),
                                    "terminal-panel-open",
                                    terminal_panel::DEFAULT_HEIGHT,
                                ))
                            }),
                    ),
            )
            .when(crate::settings::get(cx).layout.status_bar, |el| {
                el.child(self.render_status_bar(window, cx))
            })
            .children(self.git_picker.as_ref().map(|(picker, _, _)| {
                div()
                    .absolute()
                    .top(px(crate::title_bar::HEIGHT + 4.))
                    .left(px(60.))
                    .child(crate::anim::appear(
                        div().child(picker.clone()),
                        "git-picker",
                    ))
            }))
            .children(crate::whats_new::render_notice(cx))
            .children(self.render_toast(cx))
            .children(self.project_search.as_ref().map(|(search, _, _)| {
                div()
                    .absolute()
                    .top(px(70.))
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(crate::anim::appear(
                        div().child(search.clone()),
                        "project-search",
                    ))
            }))
            .children(self.modal.as_ref().map(|modal| {
                div()
                    .absolute()
                    .top(px(70.))
                    .left_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(crate::anim::appear(
                        div().child(modal.picker.clone()),
                        "modal",
                    ))
            }))
    }
}

impl Workspace {
    /// The latest message, at the bottom of the window for a few seconds.
    fn render_toast(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        const SHOWN: std::time::Duration = std::time::Duration::from_secs(6);
        let message = self.message.clone()?;
        if self
            .toast
            .as_ref()
            .is_none_or(|(shown, _)| *shown != message)
        {
            self.toast = Some((message.clone(), std::time::Instant::now()));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SHOWN).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        let (_, since) = self.toast.as_ref()?;
        if since.elapsed() >= SHOWN {
            return None;
        }
        let theme = theme(cx);
        Some(
            div()
                .absolute()
                .bottom(px(40.))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .child(crate::anim::appear(
                    div()
                        .id("toast")
                        .max_w(px(560.))
                        .px_4()
                        .py_2()
                        .rounded_lg()
                        .bg(theme.panel_background)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_lg()
                        .text_sm()
                        .text_color(theme.text)
                        .cursor_pointer()
                        .child(message.clone())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.message = None;
                            cx.notify();
                        })),
                    message,
                ))
                .into_any_element(),
        )
    }

    /// The rendered note, as wide as the editor.
    fn render_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.preview_open {
            return None;
        }
        let editor = self.active_editor(cx)?;
        if !editor
            .read(cx)
            .path()
            .is_some_and(|p| reicod_notes::is_note(&p))
        {
            return None;
        }
        self.preview
            .update(cx, |preview, cx| preview.set_editor(&editor, cx));
        Some(
            crate::anim::slide_in(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .border_l_1()
                    .border_color(theme(cx).border)
                    .child(self.preview.clone()),
                "preview-open",
            )
            .into_any_element(),
        )
    }

    /// Next to a note: its backlinks, links and tags.
    fn render_notes_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.notes_open {
            return None;
        }
        let vault = self.vault.as_ref()?;
        let path = self.active_editor(cx)?.read(cx).path()?;
        if !reicod_notes::is_note(&path) {
            return None;
        }
        Some(
            crate::anim::slide_in(
                div()
                    .flex()
                    .h_full()
                    .child(crate::notes_panel::render(vault, &path, cx)),
                "notes-panel-open",
            )
            .into_any_element(),
        )
    }
}

fn open_settings_page(page: usize, window: &mut Window, cx: &mut App) {
    if let Some(workspace) = window.window_handle().downcast::<Workspace>() {
        crate::settings_window::open_page(workspace, Some(page), cx);
    }
}

/// The changelog in the interface language.
pub fn changelog_path() -> &'static str {
    if crate::i18n::is_ru() {
        "docs/ru/CHANGELOG.md"
    } else {
        "CHANGELOG.md"
    }
}
