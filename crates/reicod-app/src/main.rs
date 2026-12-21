// no console window in release builds
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod account;
mod anim;
mod assets;
mod debugger;
mod discord;
mod editor_view;
mod file_tree_panel;
mod find_bar;
mod fonts;
mod git_panel;
mod git_picker;
mod i18n;
mod i18n_uk;
mod keymap;
mod languages;
mod markdown_preview;
mod notes_panel;
mod pane;
mod picker;
mod project_search;
mod settings;
mod settings_window;
mod snow;
mod sync;
mod terminal_panel;
mod terminal_view;
mod text_input;
mod title_bar;
mod tooltip;
mod updater;
mod whats_new;
mod workspace;

use std::path::PathBuf;

use gpui::{
    px, size, App, AppContext as _, Bounds, Focusable, TaskExt as _, TitlebarOptions, WindowBounds,
    WindowOptions,
};

use crate::workspace::Workspace;

gpui::actions!(reicod, [Quit]);

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Every release gets a name.
pub const RELEASE_NAME: &str = "Wayfinder";

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    // `reicod [--settings] [dir | file]`
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let open_settings = args.iter().any(|a| a == "--settings");
    args.retain(|a| a != "--settings");
    let arg = args.first().map(PathBuf::from);
    let (root, file) = match arg {
        Some(path) if path.is_file() => (path.parent().map(PathBuf::from), Some(path)),
        Some(path) => (Some(path), None),
        None => (std::env::current_dir().ok(), None),
    };

    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            fonts::load(cx);
            settings::init(cx);
            whats_new::init(cx);
            account::init(cx);
            sync::init(cx);
            updater::init(cx);
            discord::init(cx);
            debugger::init(cx);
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
                    if open_settings {
                        window.defer(cx, |window, cx| {
                            window.dispatch_action(Box::new(workspace::OpenSettings), cx)
                        });
                    }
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
