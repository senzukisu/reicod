//! Small, quiet animations: things fade in and settle a few pixels,
//! switches slide. Nothing loops and nothing lasts longer than a blink.

use std::cell::RefCell;
use std::time::Duration;

use gpui::{px, Animation, AnimationExt, ElementId, IntoElement, SharedString, Styled};

/// Fast at first, then a long soft landing. Gentler than a quint, which
/// looks like a jump at these durations.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

fn animation(ms: u64) -> Animation {
    Animation::new(Duration::from_millis(ms)).with_easing(ease_out)
}

/// Popups, menus, the palette: fade in and drop into place.
pub fn appear<E>(element: E, id: impl Into<ElementId>) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    settle(element, id, 180, 6.)
}

/// A whole page of content: a little slower, a little further.
pub fn page<E>(element: E, id: impl Into<ElementId>) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    settle(element, id, 260, 10.)
}

fn settle<E>(element: E, id: impl Into<ElementId>, ms: u64, distance: f32) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    element.with_animation(id, animation(ms), move |el, delta| {
        el.opacity(delta)
            .relative()
            .top(px((1. - delta) * -distance))
    })
}

/// A side panel opening: fades in while it slides over from the right.
pub fn slide_in<E>(element: E, id: impl Into<ElementId>) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    element.with_animation(id, animation(220), |el, delta| {
        el.opacity(delta).relative().left(px((1. - delta) * 16.))
    })
}

/// A bottom panel opening: grows up to `height`.
pub fn grow<E>(element: E, id: impl Into<ElementId>, height: f32) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    element.with_animation(id, animation(200), move |el, delta| {
        el.h(px(height * delta)).opacity(0.4 + 0.6 * delta)
    })
}

thread_local! {
    /// The switch that was just clicked. Only it slides; the others are
    /// drawn in place, so opening a page doesn't set every switch moving.
    static LAST_TOGGLED: RefCell<Option<SharedString>> = const { RefCell::new(None) };
}

pub fn mark_toggled(id: &SharedString) {
    LAST_TOGGLED.with(|last| *last.borrow_mut() = Some(id.clone()));
}

pub fn was_toggled(id: &SharedString) -> bool {
    LAST_TOGGLED.with(|last| last.borrow().as_ref() == Some(id))
}

/// Moves `knob` from one end of `travel` to the other.
pub fn slide<E>(knob: E, id: impl Into<ElementId>, on: bool, travel: f32) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    knob.with_animation(id, animation(180), move |el, delta| {
        let progress = if on { delta } else { 1. - delta };
        el.ml(px(progress * travel))
    })
}
