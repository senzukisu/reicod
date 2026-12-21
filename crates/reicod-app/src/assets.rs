//! Files built into the binary: the icons drawn with `svg().path("icons/…")`.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString, Styled};

pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../assets/icons/", $name, ".svg")))),*
        ];
    };
}

icons![
    "bug",
    "check",
    "chevron-down",
    "chevron-right",
    "close",
    "eye",
    "file",
    "folder",
    "git",
    "list",
    "panel-left",
    "panel-right",
    "refresh",
    "search",
    "settings",
    "terminal",
    "undo",
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| (*name).into())
            .collect())
    }
}

/// A monochrome icon by name, tinted with `color`.
pub fn icon(name: &str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    let path = format!("icons/{name}.svg");
    debug_assert!(ICONS.iter().any(|(p, _)| *p == path), "no {path}");
    gpui::svg()
        .path(path)
        .size(gpui::px(size))
        .flex_none()
        .text_color(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_load() {
        let svg = Assets.load("icons/search.svg").unwrap().unwrap();
        assert!(svg.starts_with(b"<svg"));
        assert!(Assets.load("icons/nope.svg").unwrap().is_none());
    }
}
