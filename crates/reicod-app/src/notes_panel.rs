//! The panel on the right of a note: what links here, what it links to, its tags.

use std::path::{Path, PathBuf};

use gpui::{div, prelude::*, px, AnyElement, Context, ElementId, SharedString};
use reicod_notes::Vault;
use reicod_ui::theme;

use crate::i18n::t;
use crate::workspace::Workspace;

pub const WIDTH: f32 = 280.;

/// `path` is the note open in the editor.
pub fn render(vault: &Vault, path: &Path, cx: &mut Context<Workspace>) -> AnyElement {
    let theme = theme(cx).clone();
    let root = vault.root().to_path_buf();
    let name = |p: &Path| -> SharedString {
        p.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into()
    };
    let relative = |p: &Path| -> SharedString {
        p.parent()
            .and_then(|dir| dir.strip_prefix(&root).ok())
            .map(|d| d.display().to_string())
            .filter(|d| !d.is_empty())
            .unwrap_or_default()
            .into()
    };

    let header = |title: &'static str, count: usize| {
        div()
            .pt_4()
            .pb_1()
            .px_3()
            .flex()
            .justify_between()
            .text_xs()
            .text_color(theme.text_muted)
            .child(title)
            .child(count.to_string())
    };
    let empty = |text: &'static str| {
        div()
            .px_3()
            .py_1()
            .text_sm()
            .text_color(theme.text_muted)
            .child(text)
    };

    // what links here
    let backlinks = vault.backlinks(path);
    let mut back = div()
        .flex()
        .flex_col()
        .child(header(t("Ссылаются сюда", "Linked from"), backlinks.len()));
    if backlinks.is_empty() {
        back = back.child(empty(t("Пока ни одна заметка", "No notes yet")));
    }
    for (ix, link) in backlinks.into_iter().enumerate() {
        let (from, line) = (link.from.clone(), link.line);
        back = back.child(
            div()
                .id(ElementId::NamedInteger("backlink".into(), ix as u64))
                .mx_1()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(|el| el.bg(theme.element_hover))
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().text_sm().child(name(&link.from)))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(relative(&link.from)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(link.context),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file_at(from.clone(), line, window, cx)
                })),
        );
    }

    // what this note links to
    let note = vault.note(path);
    let mut targets: Vec<(String, Option<PathBuf>)> = Vec::new();
    for link in note.map(|n| n.links.as_slice()).unwrap_or_default() {
        if link.target.is_empty()
            || targets
                .iter()
                .any(|(t, _)| t.eq_ignore_ascii_case(&link.target))
        {
            continue;
        }
        targets.push((link.target.clone(), vault.resolve(&link.target, path)));
    }
    let mut out = div()
        .flex()
        .flex_col()
        .child(header(t("Ссылки", "Links"), targets.len()));
    if targets.is_empty() {
        out = out.child(empty(t(
            "Напишите [[имя]], чтобы связать",
            "Type [[name]] to link",
        )));
    }
    for (ix, (target, resolved)) in targets.into_iter().enumerate() {
        let missing = resolved.is_none();
        let follow = target.clone();
        out = out.child(
            div()
                .id(ElementId::NamedInteger("outlink".into(), ix as u64))
                .mx_1()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(|el| el.bg(theme.element_hover))
                .flex()
                .justify_between()
                .text_sm()
                .text_color(if missing {
                    theme.text_muted
                } else {
                    theme.text_accent
                })
                .child(target)
                .when(missing, |el| {
                    el.child(div().text_xs().child(t("создать", "create")))
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.follow_link(&follow, window, cx)),
                ),
        );
    }

    // tags
    let tags = note.map(|n| n.tags.clone()).unwrap_or_default();
    let mut tag_list = div().px_3().flex().flex_wrap().gap_1();
    for (ix, tag) in tags.iter().enumerate() {
        let open = tag.to_lowercase();
        tag_list = tag_list.child(
            div()
                .id(ElementId::NamedInteger("tag".into(), ix as u64))
                .px_2()
                .py_0p5()
                .rounded_md()
                .text_xs()
                .cursor_pointer()
                .bg(theme.element_selected)
                .text_color(theme.text_accent)
                .hover(|el| el.bg(theme.element_hover))
                .child(format!("#{tag}"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.show_notes_with_tag(&open, window, cx)
                })),
        );
    }
    let tag_section = div()
        .flex()
        .flex_col()
        .child(header(t("Теги", "Tags"), tags.len()))
        .when(tags.is_empty(), |el| {
            el.child(empty(t("Добавьте #тег в текст", "Add a #tag to the text")))
        })
        .child(tag_list);

    div()
        .id("notes-panel")
        .w(px(WIDTH))
        .flex_none()
        .h_full()
        .overflow_y_scroll()
        .pb_4()
        .bg(theme.panel_background)
        .border_l_1()
        .border_color(theme.border)
        .child(
            div()
                .h(px(34.))
                .px_3()
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(theme.border)
                .child(div().text_sm().child(name(path)))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(crate::tr!(
                            "{} заметок",
                            "{} notes",
                            "{} нотаток",
                            vault.len()
                        )),
                ),
        )
        .child(back)
        .child(out)
        .child(tag_section)
        .into_any_element()
}
