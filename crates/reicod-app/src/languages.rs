use std::sync::Arc;

use gpui::{App, Global};
use reicod_syntax::LanguageRegistry;

pub struct Languages(pub Arc<LanguageRegistry>);

impl Global for Languages {}

pub fn init(cx: &mut App) {
    cx.set_global(Languages(Arc::new(LanguageRegistry::builtin())));
}

pub fn registry(cx: &App) -> Arc<LanguageRegistry> {
    cx.global::<Languages>().0.clone()
}
