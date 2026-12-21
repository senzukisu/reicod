//! A little snow on the start screen around New Year. It never falls over an
//! open file, and it stops as soon as the window is in the background.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    canvas, fill, point, prelude::*, px, size, Bounds, Context, Hsla, IntoElement, Subscription,
    Task, Window,
};
use reicod_ui::theme;

const FLAKES: u32 = 70;
/// Slow, small dots look smooth at 30 frames a second, for half the work.
const FRAME: Duration = Duration::from_millis(33);

/// From December 15 to January 10.
fn in_season(days_since_1970: i64) -> bool {
    let (month, day) = month_and_day(days_since_1970);
    (month == 12 && day >= 15) || (month == 1 && day <= 10)
}

/// Days to a calendar date, counting years from March so that the leap day
/// comes last (Howard Hinnant's `civil_from_days`).
fn month_and_day(days_since_1970: i64) -> (i64, i64) {
    let day_of_era = (days_since_1970 + 719_468).rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let m = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * m + 2) / 5 + 1;
    (if m < 10 { m + 3 } else { m - 9 }, day)
}

struct Flake {
    /// Center, as fractions of the area.
    x: f32,
    y: f32,
    /// Diameter in pixels.
    size: f32,
    opacity: f32,
}

/// A fixed random number from 0 to 1 for flake `n`.
fn scatter(n: u32, salt: u32) -> f32 {
    let mut x = (n + 1).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    ((x ^ (x >> 15)) >> 8) as f32 / (1 << 24) as f32
}

/// Where flake `n` is after `t` seconds. Everything comes from its number, so
/// there is no state to keep.
fn flake(n: u32, t: f32) -> Flake {
    let part = |salt: u32| scatter(n, salt);
    let depth = part(1);
    let y = (part(2) + t * (0.02 + 0.035 * depth)).fract();
    let sway = (t * (0.3 + 0.5 * part(3)) + n as f32).sin() * 0.012;
    Flake {
        x: (part(4) + sway).rem_euclid(1.),
        y,
        size: 1.5 + 2.5 * depth,
        // appears at the top and melts toward the bottom
        opacity: (0.2 + 0.45 * depth) * (y / 0.08).min(1.) * ((1. - y) / 0.25).min(1.),
    }
}

pub struct Snow {
    started: Instant,
    next_frame: Option<Task<()>>,
    _activation: Subscription,
}

impl Snow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            started: Instant::now(),
            next_frame: None,
            _activation: cx.observe_window_activation(window, |_, _, cx| cx.notify()),
        }
    }

    /// In season and not turned off in the settings.
    pub fn wanted(cx: &gpui::App) -> bool {
        let days = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64 / 86_400);
        crate::settings::get(cx).layout.snow && in_season(days)
    }
}

impl Render for Snow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.next_frame = window.is_window_active().then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FRAME).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
        });
        let t = self.started.elapsed().as_secs_f32();
        let theme = theme(cx);
        // white flakes would be lost on the light theme
        let color = if theme.is_dark {
            gpui::white()
        } else {
            theme.text_accent
        };
        canvas(
            |_, _, _| {},
            move |area, _, window, _| {
                for n in 0..FLAKES {
                    let f = flake(n, t);
                    let origin = point(
                        area.left() + area.size.width * f.x,
                        area.top() + area.size.height * f.y,
                    );
                    let bounds = Bounds::new(origin, size(px(f.size), px(f.size)));
                    let color = Hsla {
                        a: f.opacity,
                        ..color
                    };
                    window.paint_quad(fill(bounds, color).corner_radii(px(f.size / 2.)));
                }
            },
        )
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_around_new_year() {
        // 2026-12-14, 12-15, 12-31, then 2027-01-10, 01-11 and a leap day
        assert_eq!(month_and_day(20_801), (12, 14));
        assert!(!in_season(20_801));
        assert!(in_season(20_802));
        assert_eq!(month_and_day(20_818), (12, 31));
        assert!(in_season(20_818));
        assert!(in_season(20_828));
        assert!(!in_season(20_829));
        assert_eq!(month_and_day(19_782), (2, 29));
    }

    #[test]
    fn flakes_stay_inside_and_fade_at_the_edges() {
        for n in 0..FLAKES {
            for step in 0..200 {
                let f = flake(n, step as f32 * 0.7);
                assert!((0. ..=1.).contains(&f.x) && (0. ..=1.).contains(&f.y));
                assert!((0. ..=0.65).contains(&f.opacity));
                if f.y > 0.99 {
                    assert!(f.opacity < 0.05);
                }
            }
        }
    }
}
