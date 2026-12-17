//! "What's new": after an update a small notice offers the release notes, and
//! they open in a window of their own. The notes are the CHANGELOG, built in.

use gpui::{
    div, prelude::*, px, size, App, Bounds, Context, Entity, Global, TitlebarOptions, Window,
    WindowBounds, WindowControlArea, WindowHandle, WindowOptions,
};
use reicod_ui::theme;

use crate::i18n::t;
use crate::markdown_preview::MarkdownPreview;
use crate::{title_bar, RELEASE_NAME, VERSION};

const CHANGELOG_EN: &str = include_str!("../../../CHANGELOG.md");
const CHANGELOG_RU: &str = include_str!("../../../docs/ru/CHANGELOG.md");

/// Set at startup when ReiCod was updated since it last ran: the version it
/// was before, if known. Cleared once the notice is opened or closed.
pub struct Updated(pub Option<String>);

impl Global for Updated {}

struct OpenWindow(WindowHandle<WhatsNew>);

impl Global for OpenWindow {}

/// Notes the version and, if it changed since the last run, raises the notice.
pub fn init(cx: &mut App) {
    if let Some(previous) = record_version() {
        cx.set_global(Updated(previous));
    }
}

/// `Some(previous)` when this run is the first since an update.
fn record_version() -> Option<Option<String>> {
    let dir = reicod_settings::config_dir()?;
    let file = dir.join("last-version");
    let previous = std::fs::read_to_string(&file).ok();
    if previous.as_deref().map(str::trim) == Some(VERSION) {
        return None;
    }
    // a folder with nothing in it is a fresh install, not an update
    let used = previous.is_some()
        || std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_some());
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&file, VERSION);
    used.then(|| previous.map(|v| v.trim().to_owned()))
}

pub fn dismiss(cx: &mut App) {
    if cx.has_global::<Updated>() {
        cx.remove_global::<Updated>();
    }
}

/// The notes for this version, and for any skipped since `previous`.
pub fn notes(changelog: &str, current: &str, previous: Option<&str>) -> String {
    let mut sections = Vec::new();
    let mut first = None;
    for section in changelog.split("\n## [").skip(1) {
        let Some((version, rest)) = section.split_once(']') else {
            continue;
        };
        // the link list at the end of the file isn't part of the last section
        let body = rest.split("\n[").next().unwrap_or(rest).trim_end();
        // "«Name» — 2026-12-16" on the heading line: the date goes below, dimmed
        let (head, body) = body.split_once('\n').unwrap_or((body, ""));
        let (name, date) = head.split_once(" — ").unwrap_or((head, ""));
        let date = date.trim();
        let date = if date.is_empty() {
            String::new()
        } else {
            format!("\n\n> {date}")
        };
        let text = format!("## {version}{}{date}\n{body}", name.trim_end());
        first.get_or_insert_with(|| text.clone());
        let wanted = match previous {
            Some(previous) => {
                reicod_github::release::is_newer(version, previous)
                    && !reicod_github::release::is_newer(version, current)
            }
            None => version == current,
        };
        if wanted {
            sections.push(text);
        }
    }
    if sections.is_empty() {
        // a build from source: what's there so far
        return first.unwrap_or_default();
    }
    sections.join("\n\n")
}

/// Opens the notes window, or brings it forward.
pub fn open(cx: &mut App) {
    let previous = cx.try_global::<Updated>().and_then(|u| u.0.clone());
    dismiss(cx);
    if let Some(OpenWindow(handle)) = cx.try_global::<OpenWindow>() {
        let handle = *handle;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }
    let changelog = if crate::i18n::is_ru() {
        CHANGELOG_RU
    } else {
        CHANGELOG_EN
    };
    let text = notes(changelog, VERSION, previous.as_deref());
    let bounds = Bounds::centered(None, size(px(760.), px(640.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(t("Что нового — ReiCod", "What's new — ReiCod").into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(size(px(480.), px(360.))),
        ..Default::default()
    };
    let window = cx.open_window(options, move |_, cx| {
        let preview = cx.new(|_| MarkdownPreview::with_text(&text));
        cx.new(|_| WhatsNew { preview })
    });
    cx.spawn(async move |cx| {
        let handle = window.await?;
        cx.update(|cx| cx.set_global(OpenWindow(handle)));
        anyhow::Ok(())
    })
    .detach_and_log_err(cx);
}

pub struct WhatsNew {
    preview: Entity<MarkdownPreview>,
}

impl Render for WhatsNew {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx).clone();
        let repo = crate::workspace::REPO_URL;
        let all = format!("{repo}/blob/main/{}", crate::workspace::changelog_path());
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.editor_background)
            .text_color(theme.text)
            .font_family(theme.ui_font_family.clone())
            .text_size(px(theme.ui_font_size))
            .child(
                div()
                    .h(px(title_bar::HEIGHT))
                    .flex_none()
                    .flex()
                    .items_center()
                    .bg(theme.title_bar_background)
                    .child(
                        div()
                            .id("whats-new-drag")
                            .flex_1()
                            .h_full()
                            .pl_4()
                            .flex()
                            .items_center()
                            .gap_2()
                            .window_control_area(WindowControlArea::Drag)
                            .child(t("Что нового", "What's new"))
                            .child(
                                div()
                                    .text_color(theme.text_muted)
                                    .child(format!("ReiCod {VERSION} «{RELEASE_NAME}»")),
                            ),
                    )
                    .child(title_bar::window_buttons(window, cx)),
            )
            .child(div().flex_1().min_h_0().child(self.preview.clone()))
            .child(
                div()
                    .flex_none()
                    .px_6()
                    .py_3()
                    .border_t_1()
                    .border_color(theme.border)
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .id("whats-new-all")
                            .cursor_pointer()
                            .text_sm()
                            .text_color(theme.text_accent)
                            .hover(|s| s.underline())
                            .child(t("Все изменения на GitHub", "Every change on GitHub"))
                            .on_click(move |_, _, cx| cx.open_url(&all)),
                    ),
            )
    }
}

/// The notice in the corner of the main window after an update.
pub fn render_notice(cx: &App) -> Option<gpui::AnyElement> {
    cx.try_global::<Updated>()?;
    let theme = theme(cx);
    let notice = div()
        .id("whats-new-notice")
        .w(px(280.))
        .p_3()
        .rounded_lg()
        .bg(theme.panel_background)
        .border_1()
        .border_color(theme.border)
        .shadow_lg()
        .flex()
        .items_start()
        .gap_3()
        .cursor_pointer()
        .hover(|s| s.border_color(theme.text_accent.opacity(0.6)))
        .on_click(|_, _, cx| open(cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(t("ReiCod обновлён", "ReiCod was updated")),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(format!("{VERSION} «{RELEASE_NAME}»")),
                )
                .child(
                    div()
                        .pt_1()
                        .text_xs()
                        .text_color(theme.text_accent)
                        .child(t("Посмотреть, что нового →", "See what's new →")),
                ),
        )
        .child(
            div()
                .id("whats-new-close")
                .px_1()
                .rounded_sm()
                .text_color(theme.text_muted)
                .hover(|s| s.bg(theme.element_hover))
                .child("×")
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                    dismiss(cx);
                    cx.refresh_windows();
                }),
        );
    Some(
        div()
            .absolute()
            .bottom(px(36.))
            .right(px(16.))
            .child(crate::anim::appear(notice, "whats-new-notice"))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::notes;

    const LOG: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n- next\n\n\
## [0.4.0] «Wayfinder» — 2027-01-10\n\n- minimap\n\n\
## [0.3.1] «Marginalia» — 2026-12-16\n\n- avatar\n\n\
## [0.3.0] «Marginalia» — 2026-12-16\n\n- notes\n\n\
[0.3.1]: https://example.com\n[0.3.0]: https://example.com\n";

    #[test]
    fn this_version_only() {
        let text = notes(LOG, "0.4.0", None);
        assert!(text.starts_with("## 0.4.0 «Wayfinder»\n\n> 2027-01-10\n"));
        assert!(text.contains("minimap"));
        assert!(!text.contains("avatar"));
    }

    #[test]
    fn skipped_versions_too() {
        let text = notes(LOG, "0.4.0", Some("0.3.0"));
        assert!(text.contains("minimap") && text.contains("avatar"));
        assert!(!text.contains("notes") && !text.contains("next"));
    }

    #[test]
    fn last_section_stops_before_links() {
        let text = notes(LOG, "0.3.0", None);
        assert!(text.ends_with("- notes"));
    }

    #[test]
    fn unknown_version_shows_the_newest() {
        assert!(notes(LOG, "9.9.9", None).contains("next"));
    }
}
