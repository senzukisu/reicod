//! ReiCod Setup: a small window that installs ReiCod into a folder of your
//! choice, or removes it again (`reicod-setup --uninstall`).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod install;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    div, img, prelude::*, px, rgb, size, App, Bounds, Context, Image, ImageFormat,
    PathPromptOptions, SharedString, TitlebarOptions, Window, WindowBounds, WindowControlArea,
    WindowOptions,
};
use reicod_ui::{theme, Theme};

/// The app itself, gzipped by build.rs.
const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reicod.exe.gz"));
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn ru() -> bool {
    sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("ru"))
}

fn t(ru_text: &'static str, en_text: &'static str) -> &'static str {
    if ru() {
        ru_text
    } else {
        en_text
    }
}

#[derive(Clone)]
enum Stage {
    Ready,
    Working,
    Installed(PathBuf),
    Removed,
    Failed(String),
}

struct Setup {
    uninstall: bool,
    /// `--update <dir>`: install over an existing copy without asking, then start it.
    update: bool,
    dir: PathBuf,
    start_menu: bool,
    desktop: bool,
    /// "Open with ReiCod" in the Explorer right-click menu.
    explorer: bool,
    launch: bool,
    keep_data: bool,
    stage: Stage,
    progress: Arc<Mutex<(f32, &'static str)>>,
}

impl Setup {
    fn new(uninstall: bool, update: Option<PathBuf>) -> Self {
        let dir = if let Some(dir) = &update {
            dir.clone()
        } else if uninstall {
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(PathBuf::from))
                .unwrap_or_else(install::default_dir)
        } else {
            install::installed_dir().unwrap_or_else(install::default_dir)
        };
        Self {
            uninstall,
            update: update.is_some(),
            dir,
            start_menu: true,
            desktop: false,
            explorer: true,
            launch: true,
            keep_data: true,
            stage: Stage::Ready,
            progress: Arc::new(Mutex::new((0.0, ""))),
        }
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Выбрать", "Choose").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = this.update(cx, |this, cx| {
                        // installing into "D:\Tools" means "D:\Tools\ReiCod"
                        this.dir = if path.ends_with("ReiCod") {
                            path
                        } else {
                            path.join("ReiCod")
                        };
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Working;
        cx.notify();
        let progress = self.progress.clone();
        let (uninstall, keep_data) = (self.uninstall, self.keep_data);
        let options = install::Options {
            dir: self.dir.clone(),
            // an update keeps the shortcuts the user already has
            start_menu: self.start_menu && !self.update,
            desktop: self.desktop && !self.update,
            // an update leaves the menu as the user set it
            explorer: (self.explorer && !self.update)
                .then(|| t("Открыть с помощью ReiCod", "Open with ReiCod").to_owned()),
            register: true,
            wait_for_exit: self.update,
        };
        let result = Arc::new(Mutex::new(None));
        let slot = result.clone();
        cx.background_spawn(async move {
            let outcome = if uninstall {
                install::uninstall(&options.dir, keep_data, true).map(|_| None)
            } else {
                let report = |f: f32, step: &'static str| *progress.lock().unwrap() = (f, step);
                install::install(&options, PAYLOAD, &report).map(Some)
            };
            *slot.lock().unwrap() = Some(outcome);
        })
        .detach();
        // repaint the progress bar until the work is done
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(50))
                .await;
            let outcome = result.lock().unwrap().take();
            let done = outcome.is_some();
            let updated = this.update(cx, |this, cx| {
                if let Some(outcome) = outcome {
                    this.stage = match outcome {
                        Ok(Some(exe)) if this.update => {
                            // straight back into the new version
                            let _ = std::process::Command::new(&exe).spawn();
                            cx.quit();
                            Stage::Installed(exe)
                        }
                        Ok(Some(exe)) => Stage::Installed(exe),
                        Ok(None) => Stage::Removed,
                        Err(err) => Stage::Failed(err.to_string()),
                    };
                }
                cx.notify();
            });
            if done || updated.is_err() {
                break;
            }
        })
        .detach();
    }

    fn finish(&mut self, window: &mut Window) {
        if let (Stage::Installed(exe), true) = (&self.stage, self.launch) {
            let _ = std::process::Command::new(exe).spawn();
        }
        window.remove_window();
    }
}

impl Render for Setup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let icon = img(Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../../../assets/icon.png").to_vec(),
        )))
        .size(px(64.));

        let title = if self.uninstall {
            t("Удаление ReiCod", "Uninstall ReiCod")
        } else if self.update {
            t("Обновление ReiCod", "Updating ReiCod")
        } else {
            t("Установка ReiCod", "Install ReiCod")
        };
        let subtitle: SharedString = if self.uninstall {
            t(
                "Программа будет удалена с этого компьютера.",
                "ReiCod will be removed from this computer.",
            )
            .into()
        } else {
            format!(
                "{} {VERSION} · {}",
                t("Версия", "Version"),
                t(
                    "быстрый редактор кода и заметок",
                    "a fast code and notes editor"
                )
            )
            .into()
        };

        let body = match self.stage.clone() {
            Stage::Ready => self.render_options(cx).into_any_element(),
            Stage::Working => {
                let (fraction, _) = *self.progress.lock().unwrap();
                let fraction = if self.uninstall { 0.6 } else { fraction };
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_color(theme.text_muted).child(if self.uninstall {
                        t("Удаляем…", "Removing…")
                    } else {
                        t("Копируем файлы…", "Copying files…")
                    }))
                    .child(
                        div()
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .bg(theme.element_selected)
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(fraction.clamp(0.02, 1.0)))
                                    .rounded_full()
                                    .bg(theme.text_accent),
                            ),
                    )
                    .into_any_element()
            }
            Stage::Installed(_) => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_lg()
                        .text_color(theme.text)
                        .child(t("Готово!", "All set!")),
                )
                .child(div().text_color(theme.text_muted).child(format!(
                    "{} {}",
                    t("ReiCod установлен в", "ReiCod is installed in"),
                    self.dir.display()
                )))
                .child(
                    checkbox(
                        "launch",
                        t("Запустить ReiCod", "Launch ReiCod"),
                        self.launch,
                        &theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.launch = !this.launch;
                        cx.notify();
                    })),
                )
                .into_any_element(),
            Stage::Removed => div()
                .text_color(theme.text)
                .child(t(
                    "ReiCod удалён. Спасибо, что попробовали!",
                    "ReiCod has been removed. Thanks for trying it!",
                ))
                .into_any_element(),
            Stage::Failed(err) => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_color(theme.error)
                        .child(t("Не получилось", "Something went wrong")),
                )
                .child(div().text_sm().text_color(theme.text_muted).child(err))
                .into_any_element(),
        };

        let (label, primary) = match (&self.stage, self.uninstall) {
            (Stage::Ready, false) => (t("Установить", "Install"), true),
            (Stage::Ready, true) => (t("Удалить", "Uninstall"), true),
            (Stage::Working, _) => (t("Подождите…", "Please wait…"), false),
            (Stage::Failed(_), _) => (t("Попробовать ещё раз", "Try again"), true),
            _ => (t("Готово", "Finish"), true),
        };
        let action = button("primary", label, primary, &theme).on_click(cx.listener(
            |this, _, window, cx| match this.stage {
                Stage::Ready | Stage::Failed(_) => this.start(cx),
                Stage::Working => {}
                _ => this.finish(window),
            },
        ));
        let can_cancel = matches!(self.stage, Stage::Ready | Stage::Failed(_));

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.ui_font_family.clone())
            .text_size(px(14.))
            .child(
                // own title bar: drag area plus a close button
                div()
                    .h(px(36.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .pl_4()
                            .flex()
                            .items_center()
                            .text_sm()
                            .text_color(theme.text_muted)
                            .window_control_area(WindowControlArea::Drag)
                            .child("ReiCod Setup"),
                    )
                    .child(
                        div()
                            .id("close")
                            .w(px(46.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(theme.text_muted)
                            .hover(|el| el.bg(rgb(0xc42b1c)).text_color(gpui::white()))
                            .window_control_area(WindowControlArea::Close)
                            .child("✕"),
                    ),
            )
            .child(
                div()
                    .px_8()
                    .pt_2()
                    .pb_6()
                    .flex()
                    .items_center()
                    .gap_5()
                    .child(icon)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().text_2xl().child(title))
                            .child(div().text_color(theme.text_muted).child(subtitle)),
                    ),
            )
            .child(div().flex_1().px_8().child(body))
            .child(
                div()
                    .px_8()
                    .py_4()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .bg(theme.panel_background)
                    .when(can_cancel, |row| {
                        row.child(
                            button("cancel", t("Отмена", "Cancel"), false, &theme)
                                .on_click(|_, window, _| window.remove_window()),
                        )
                    })
                    .child(action),
            )
    }
}

impl Setup {
    fn render_options(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        if self.uninstall {
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .child(self.dir.display().to_string()),
                )
                .child(
                    checkbox(
                        "keep-data",
                        t(
                            "Сохранить настройки (папка data)",
                            "Keep settings (the data folder)",
                        ),
                        self.keep_data,
                        &theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.keep_data = !this.keep_data;
                        cx.notify();
                    })),
                );
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_sm().text_color(theme.text_muted).child(t(
                "Папка установки. Программа и её настройки будут лежать здесь.",
                "Install folder. The program and its settings live here.",
            )))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(32.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.editor_background)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(self.dir.display().to_string()),
                    )
                    .child(
                        button("browse", t("Изменить…", "Browse…"), false, &theme)
                            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
                    ),
            )
            .child(
                checkbox(
                    "start-menu",
                    t("Ярлык в меню «Пуск»", "Start menu shortcut"),
                    self.start_menu,
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.start_menu = !this.start_menu;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "desktop",
                    t("Ярлык на рабочем столе", "Desktop shortcut"),
                    self.desktop,
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.desktop = !this.desktop;
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "explorer",
                    t(
                        "«Открыть с помощью ReiCod» в меню Проводника",
                        "\"Open with ReiCod\" in the Explorer menu",
                    ),
                    self.explorer,
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.explorer = !this.explorer;
                    cx.notify();
                })),
            )
            .child(div().text_xs().text_color(theme.text_muted).child(format!(
                "{} {} MB",
                t("Займёт около", "Takes about"),
                env!("REICOD_EXE_MB")
            )))
    }
}

fn button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(32.))
        .px_4()
        .flex()
        .items_center()
        .rounded_md()
        .cursor_pointer()
        .when(primary, |el| {
            el.bg(theme.text_accent)
                .text_color(theme.background)
                .hover(|el| el.opacity(0.9))
        })
        .when(!primary, |el| {
            el.border_1()
                .border_color(theme.border)
                .text_color(theme.text)
                .hover(|el| el.bg(theme.element_hover))
        })
        .child(label)
}

fn checkbox(
    id: &'static str,
    label: &'static str,
    on: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .child(
            div()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_sm()
                .border_1()
                .border_color(if on { theme.text_accent } else { theme.border })
                .when(on, |el| {
                    el.bg(theme.text_accent).text_color(theme.background)
                })
                .text_xs()
                .child(if on { "✓" } else { "" }),
        )
        .child(label)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // uninstall.exe is this same program; opened by hand it has no flag,
    // so its own name says what it's for
    let uninstall = args.iter().any(|a| a == "--uninstall")
        || std::env::current_exe().is_ok_and(|exe| install::is_uninstaller(&exe));
    let update = args
        .iter()
        .position(|a| a == "--update")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_global(Theme::dark());
        let bounds = Bounds::centered(None, size(px(600.), px(420.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("ReiCod Setup".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                is_resizable: false,
                ..Default::default()
            },
            move |_, cx| {
                cx.new(|cx| {
                    let mut setup = Setup::new(uninstall, update);
                    if setup.update {
                        setup.start(cx);
                    }
                    setup
                })
            },
        )
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
