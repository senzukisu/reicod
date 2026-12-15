use std::sync::Arc;

use gpui::{App, Global};
use reicod_syntax::LanguageRegistry;

/// Set by `settings::apply`.
pub struct Languages(pub Arc<LanguageRegistry>);

impl Global for Languages {}

pub fn registry(cx: &App) -> Arc<LanguageRegistry> {
    cx.global::<Languages>().0.clone()
}
