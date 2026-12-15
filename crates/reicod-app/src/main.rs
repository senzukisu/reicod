// В релизной сборке на Windows не открываем консольное окно рядом с приложением.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod editor_view;
mod file_tree_panel;
mod keymap;
mod title_bar;
mod workspace;

use std::path::PathBuf;

use gpui::{
    px, size, App, AppContext as _, Bounds, Focusable, TaskExt as _, TitlebarOptions, WindowBounds,
    WindowOptions,
};
use reicod_ui::Theme;

use crate::workspace::Workspace;

gpui::actions!(reicod, [Quit]);

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // `reicod [путь]`: папка — открыть как проект; файл — открыть его и его папку.
    let arg = std::env::args().nth(1).map(PathBuf::from);
    let (root, file) = match arg {
        Some(path) if path.is_file() => (path.parent().map(PathBuf::from), Some(path)),
        Some(path) => (Some(path), None),
        None => (std::env::current_dir().ok(), None),
    };

    gpui_platform::application().run(move |cx: &mut App| {
        Theme::init(cx);
        keymap::bind_keys(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());

        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("ReiCod".into()),
                    // Системный заголовок не рисуем — у нас свой (title_bar.rs).
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let workspace = cx.new(|cx| Workspace::new(window, cx));
                workspace.update(cx, |ws, cx| {
                    if let Some(root) = &root {
                        ws.open_folder_path(root, window, cx);
                    }
                    if let Some(file) = file.clone() {
                        ws.open_file(file, window, cx);
                    }
                    if root.is_none() && file.is_none() {
                        ws.focus_handle(cx).focus(window, cx);
                    }
                });
                workspace
            },
        )
        // open_window асинхронный: окно создаётся в задаче. Ошибку (например, нет GPU)
        // просто пишем в лог.
        .detach_and_log_err(cx);
        // Закрыли последнее окно — выходим (на macOS приложения обычно остаются, но нам так проще).
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
