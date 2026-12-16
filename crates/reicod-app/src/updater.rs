//! Updates from GitHub releases: a check at startup, a download with a
//! progress bar, then the installer replaces the program and restarts it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{App, AppContext, Context, Entity, Global, Task};
use reicod_github::release::{self, Release};

use crate::workspace::REPO;
use crate::VERSION;

pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        received: u64,
        total: Option<u64>,
    },
    /// The installer is downloaded; restarting runs it.
    Ready {
        release: Release,
        installer: PathBuf,
    },
    Failed(String),
}

pub struct Updater {
    pub state: State,
    _task: Option<Task<()>>,
}

struct GlobalUpdater(Entity<Updater>);
impl Global for GlobalUpdater {}

pub fn init(cx: &mut App) {
    let updater = cx.new(|cx| {
        let mut this = Updater {
            state: State::Idle,
            _task: None,
        };
        // quietly, a few seconds after start
        if crate::settings::get(cx).general.check_for_updates {
            this.check(Duration::from_secs(4), cx);
        }
        this
    });
    cx.set_global(GlobalUpdater(updater));
}

pub fn updater(cx: &App) -> Entity<Updater> {
    cx.global::<GlobalUpdater>().0.clone()
}

/// The folder ReiCod was installed into, if it was (installer or portable).
/// A dev build in `target\` has neither `data` nor `uninstall.exe` next to it.
pub fn install_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    (dir.join("data").is_dir() || dir.join("uninstall.exe").is_file()).then_some(dir)
}

impl Updater {
    pub fn check_now(&mut self, cx: &mut Context<Self>) {
        self.check(Duration::ZERO, cx);
    }

    fn check(&mut self, delay: Duration, cx: &mut Context<Self>) {
        if matches!(self.state, State::Downloading { .. } | State::Ready { .. }) {
            return;
        }
        let quiet = !delay.is_zero();
        if !quiet {
            self.state = State::Checking;
            cx.notify();
        }
        self._task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let result = cx
                .background_spawn(async { release::latest_release(REPO) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.state = match result {
                    Ok(r) if release::is_newer(r.version(), VERSION) => State::Available(r),
                    Ok(_) => State::UpToDate,
                    // a failed background check isn't worth bothering anyone
                    Err(_) if quiet => State::Idle,
                    Err(err) => State::Failed(err.0),
                };
                cx.notify();
            });
        }));
    }

    /// Downloads the installer of the available release.
    pub fn download(&mut self, cx: &mut Context<Self>) {
        let State::Available(release) = &self.state else {
            return;
        };
        let release = release.clone();
        let Some(asset) = release.installer().cloned() else {
            // nothing to install automatically: send them to the page
            cx.open_url(&release.html_url);
            return;
        };
        if install_dir().is_none() {
            // a dev build or a copy we can't update in place
            cx.open_url(&release.html_url);
            return;
        }
        let dest = std::env::temp_dir().join(&asset.name);
        let progress = Arc::new(Mutex::new((0u64, Some(asset.size))));
        let result = Arc::new(Mutex::new(None));
        {
            let progress = progress.clone();
            let result = result.clone();
            let dest = dest.clone();
            let url = asset.browser_download_url.clone();
            cx.background_spawn(async move {
                let outcome = release::download(&url, &dest, &mut |received, total| {
                    *progress.lock().unwrap() = (received, total.or(Some(asset.size)));
                });
                *result.lock().unwrap() = Some(outcome);
            })
            .detach();
        }
        self.state = State::Downloading {
            release: release.clone(),
            received: 0,
            total: Some(asset.size),
        };
        cx.notify();

        // move the progress bar along until the download is done
        self._task = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let (received, total) = *progress.lock().unwrap();
            let outcome = result.lock().unwrap().take();
            let done = outcome.is_some();
            let alive = this.update(cx, |this, cx| {
                this.state = match outcome {
                    None => State::Downloading {
                        release: release.clone(),
                        received,
                        total,
                    },
                    Some(Ok(())) => State::Ready {
                        release: release.clone(),
                        installer: dest.clone(),
                    },
                    Some(Err(err)) => State::Failed(err.0),
                };
                cx.notify();
            });
            if done || alive.is_err() {
                break;
            }
        }));
    }

    /// Starts the installer in update mode and quits; it swaps the files and
    /// starts the new version.
    pub fn restart(&mut self, cx: &mut Context<Self>) {
        let State::Ready { installer, .. } = &self.state else {
            return;
        };
        let Some(dir) = install_dir() else { return };
        match std::process::Command::new(installer)
            .arg("--update")
            .arg(&dir)
            .spawn()
        {
            Ok(_) => cx.quit(),
            Err(err) => {
                self.state = State::Failed(err.to_string());
                cx.notify();
            }
        }
    }

    /// 0.0–1.0 while downloading.
    pub fn fraction(&self) -> Option<f32> {
        match &self.state {
            State::Downloading {
                received, total, ..
            } => Some(match total {
                Some(total) if *total > 0 => (*received as f32 / *total as f32).min(1.0),
                _ => 0.0,
            }),
            _ => None,
        }
    }
}
