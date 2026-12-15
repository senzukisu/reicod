// no console window in release builds
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod editor_view;
mod file_tree_panel;
mod keymap;
mod languages;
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

    // `reicod [dir | file]`
    let arg = std::env::args().nth(1).map(PathBuf::from);
    let (root, file) = match arg {
        Some(path) if path.is_file() => (path.parent().map(PathBuf::from), Some(path)),
        Some(path) => (Some(path), None),
        None => (std::env::current_dir().ok(), None),
    };

    gpui_platform::application().run(move |cx: &mut App| {
        Theme::init(cx);
        languages::init(cx);
        keymap::bind_keys(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());

        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                // `bounds` is the size it restores to
                window_bounds: Some(WindowBounds::Maximized(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("ReiCod".into()),
                    // we draw our own title bar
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
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
