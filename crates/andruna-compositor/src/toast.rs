//! Android toasts (ADR 0096): the queue, its timing and the bubble's
//! placement. The window that shows the bubble is [`crate::sys::toast`].
//!
//! As Android's NotificationManagerService: one toast is on screen at a
//! time, the others wait in order; a package may have at most
//! [`MAX_PACKAGE_TOASTS`] toasts queued or showing, further ones are
//! dropped. A toast fades in, stays for its duration (2 s for
//! `LENGTH_SHORT`, 3.5 s for `LENGTH_LONG`), fades out, and the next one
//! starts. Without animations (Windows' "Animation effects" off) it
//! appears and disappears at once.
//!
//! The bubble sits at the bottom center of the app's window, 64 px (at 96
//! DPI, scaled) above its bottom edge, or of the work area of the monitor
//! the app last used when it has no visible window. Text toasts carry no
//! gravity (Android ignores `setGravity` on text toasts since Android 11),
//! so this is the only placement.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::geom::Rect;

/// Most toasts one package may have queued or showing (Android's
/// `MAX_PACKAGE_TOASTS`).
pub const MAX_PACKAGE_TOASTS: usize = 5;

/// Fade in and fade out time.
pub const FADE: Duration = Duration::from_millis(200);

/// Distance of the bubble's bottom from the anchor's bottom, at 96 DPI.
pub const BOTTOM_OFFSET_PX: i32 = 64;

/// Longest toast shown (a misbehaving caller cannot keep one up).
pub const MAX_DURATION: Duration = Duration::from_secs(10);

/// A text toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub package: String,
    pub text: String,
    /// How long it stays fully visible.
    pub duration: Duration,
}

/// What the screen shows at an instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame<'a> {
    pub toast: &'a Toast,
    /// Increases with each toast shown, so the window knows when to draw a
    /// new bubble.
    pub generation: u64,
    /// Opacity, 0 to 1.
    pub alpha: f32,
}

/// The toasts waiting and the one showing.
#[derive(Debug)]
pub struct ToastQueue {
    pending: VecDeque<Toast>,
    current: Option<(Toast, Instant)>,
    generation: u64,
    fade: Duration,
}

impl ToastQueue {
    /// `fade` is [`FADE`], or zero without animations.
    pub fn new(fade: Duration) -> Self {
        Self {
            pending: VecDeque::new(),
            current: None,
            generation: 0,
            fade,
        }
    }

    pub fn set_fade(&mut self, fade: Duration) {
        self.fade = fade;
    }

    /// Queues a toast; false when its package has [`MAX_PACKAGE_TOASTS`]
    /// already (the toast is dropped, as on Android).
    pub fn push(&mut self, mut toast: Toast) -> bool {
        let n = self
            .pending
            .iter()
            .chain(self.current.as_ref().map(|(t, _)| t))
            .filter(|t| t.package == toast.package)
            .count();
        if n >= MAX_PACKAGE_TOASTS {
            return false;
        }
        toast.duration = toast.duration.min(MAX_DURATION);
        self.pending.push_back(toast);
        true
    }

    /// Drops a package's toasts (the app was removed); the one showing
    /// goes at once.
    pub fn remove_package(&mut self, package: &str) {
        self.pending.retain(|t| t.package != package);
        if self
            .current
            .as_ref()
            .is_some_and(|(t, _)| t.package == package)
        {
            self.current = None;
        }
    }

    fn total(&self, t: &Toast) -> Duration {
        self.fade * 2 + t.duration
    }

    /// Advances to `now`: the toast on screen and its opacity, or `None`
    /// when nothing shows.
    pub fn frame(&mut self, now: Instant) -> Option<Frame<'_>> {
        if let Some((t, start)) = &self.current
            && now.saturating_duration_since(*start) >= self.total(t)
        {
            self.current = None;
        }
        if self.current.is_none() {
            let next = self.pending.pop_front()?;
            self.generation += 1;
            self.current = Some((next, now));
        }
        let (t, start) = self.current.as_ref()?;
        let e = now.saturating_duration_since(*start);
        let alpha = if self.fade.is_zero() {
            1.0
        } else if e < self.fade {
            e.as_secs_f32() / self.fade.as_secs_f32()
        } else if e < self.fade + t.duration {
            1.0
        } else {
            let out = e - self.fade - t.duration;
            (1.0 - out.as_secs_f32() / self.fade.as_secs_f32()).max(0.0)
        };
        Some(Frame {
            toast: t,
            generation: self.generation,
            alpha,
        })
    }

    /// How long until the screen changes; `None` when idle.
    pub fn next_change(&self, now: Instant) -> Option<Duration> {
        let Some((t, start)) = &self.current else {
            return (!self.pending.is_empty()).then_some(Duration::ZERO);
        };
        let e = now.saturating_duration_since(*start);
        let frame = Duration::from_millis(16);
        Some(if e < self.fade {
            frame
        } else if e < self.fade + t.duration {
            self.fade + t.duration - e
        } else {
            frame.min(self.total(t).saturating_sub(e))
        })
    }

    pub fn is_idle(&self) -> bool {
        self.current.is_none() && self.pending.is_empty()
    }
}

/// Where a toast goes: the app's window, or the work area of the monitor
/// it last used; physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub area: Rect,
    pub dpi: u32,
}

/// Scales a length at 96 DPI to `dpi`.
pub fn scale(px: i32, dpi: u32) -> i32 {
    (px as i64 * dpi.max(1) as i64 / 96) as i32
}

/// The bubble's sizes at a DPI, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub padding_x: i32,
    pub padding_y: i32,
    pub font_px: f32,
    /// Widest the text may be before it wraps.
    pub max_text_width: i32,
    /// The text wraps to at most this many lines (Android's text toast).
    pub max_lines: u32,
}

impl Metrics {
    /// For an anchor: Android's toast padding (16 dp by 12 dp) and 14 sp
    /// text at 96 DPI scale, at most 400 px wide and never wider than the
    /// anchor less a margin.
    pub fn for_anchor(a: &Anchor) -> Self {
        let margin = scale(24, a.dpi);
        let padding_x = scale(16, a.dpi);
        let room = (a.area.width() - 2 * margin - 2 * padding_x).max(scale(48, a.dpi));
        Self {
            padding_x,
            padding_y: scale(12, a.dpi),
            font_px: 14.0 * a.dpi.max(1) as f32 / 96.0,
            max_text_width: room.min(scale(400, a.dpi)),
            max_lines: 2,
        }
    }
}

/// The window chrome's tooltip sizes at a DPI (ADR 0145), physical pixels:
/// Windows' tooltip look, 12 px Segoe UI with 8 by 6 px of padding, at
/// most 320 px wide, at 96 DPI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TipMetrics {
    pub padding_x: i32,
    pub padding_y: i32,
    pub font_px: f32,
    pub max_text_width: i32,
    pub radius: f32,
}

impl TipMetrics {
    pub fn at(dpi: u32) -> Self {
        Self {
            padding_x: scale(8, dpi),
            padding_y: scale(6, dpi),
            font_px: 12.0 * dpi.max(1) as f32 / 96.0,
            max_text_width: scale(320, dpi),
            radius: 4.0 * dpi.max(1) as f32 / 96.0,
        }
    }
}

/// Whether text reads right to left: its first strongly directional
/// character is Hebrew, Arabic or another right-to-left script (Unicode's
/// first-strong rule, as Android's text direction heuristic uses).
pub fn is_rtl_text(text: &str) -> bool {
    for c in text.chars() {
        let u = c as u32;
        let rtl = matches!(u,
            0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF);
        if rtl {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

/// The bubble's rectangle on screen for a bubble of `width` by `height`:
/// centered horizontally, its bottom [`BOTTOM_OFFSET_PX`] (scaled) above the
/// anchor's bottom, kept inside the anchor.
pub fn place(a: &Anchor, width: i32, height: i32) -> Rect {
    let area = a.area;
    let mut x = area.left + (area.width() - width) / 2;
    let mut y = area.bottom - scale(BOTTOM_OFFSET_PX, a.dpi) - height;
    x = x.clamp(area.left, (area.right - width).max(area.left));
    y = y.clamp(area.top, (area.bottom - height).max(area.top));
    Rect::new(x, y, x + width, y + height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(p: &str, ms: u64) -> Toast {
        Toast {
            package: p.into(),
            text: "t".into(),
            duration: Duration::from_millis(ms),
        }
    }

    #[test]
    fn fades_in_stays_fades_out_then_next() {
        let t0 = Instant::now();
        let mut q = ToastQueue::new(FADE);
        assert!(q.frame(t0).is_none());
        assert!(q.push(toast("a.b", 2000)));
        assert!(q.push(toast("c.d", 3500)));
        let f = q.frame(t0).unwrap();
        assert_eq!(
            (f.toast.package.as_str(), f.generation, f.alpha),
            ("a.b", 1, 0.0)
        );
        let f = q.frame(t0 + Duration::from_millis(100)).unwrap();
        assert!((f.alpha - 0.5).abs() < 1e-3);
        assert_eq!(
            q.frame(t0 + Duration::from_millis(1200)).unwrap().alpha,
            1.0
        );
        // Fully visible: the next change is the start of the fade out.
        assert_eq!(
            q.next_change(t0 + Duration::from_millis(1200)),
            Some(Duration::from_millis(1000))
        );
        let f = q.frame(t0 + Duration::from_millis(2300)).unwrap();
        assert!((f.alpha - 0.5).abs() < 1e-3);
        // After 2 s plus two fades, the second toast starts.
        let t1 = t0 + Duration::from_millis(2400);
        let f = q.frame(t1).unwrap();
        assert_eq!(
            (f.toast.package.as_str(), f.generation, f.alpha),
            ("c.d", 2, 0.0)
        );
        assert!(q.frame(t1 + Duration::from_millis(3900)).is_none());
        assert!(q.is_idle());
        assert_eq!(q.next_change(t1 + Duration::from_secs(5)), None);
    }

    #[test]
    fn without_animations_it_appears_and_goes_at_once() {
        let t0 = Instant::now();
        let mut q = ToastQueue::new(Duration::ZERO);
        q.push(toast("a.b", 2000));
        assert_eq!(q.frame(t0).unwrap().alpha, 1.0);
        assert_eq!(
            q.frame(t0 + Duration::from_millis(1999)).unwrap().alpha,
            1.0
        );
        assert!(q.frame(t0 + Duration::from_millis(2000)).is_none());
    }

    #[test]
    fn a_package_has_at_most_five() {
        let mut q = ToastQueue::new(FADE);
        for _ in 0..MAX_PACKAGE_TOASTS {
            assert!(q.push(toast("a.b", 1)));
        }
        assert!(!q.push(toast("a.b", 1)));
        assert!(q.push(toast("c.d", 1)));
        // The one showing counts too.
        q.frame(Instant::now());
        assert!(!q.push(toast("a.b", 1)));
        q.remove_package("a.b");
        assert_eq!(q.frame(Instant::now()).unwrap().toast.package, "c.d");
    }

    #[test]
    fn durations_are_capped() {
        let t0 = Instant::now();
        let mut q = ToastQueue::new(Duration::ZERO);
        q.push(toast("a.b", 60_000));
        q.frame(t0);
        assert!(q.frame(t0 + MAX_DURATION).is_none());
    }

    #[test]
    fn bubble_sits_above_the_bottom_center() {
        let a = Anchor {
            area: Rect::new(100, 50, 900, 650),
            dpi: 96,
        };
        assert_eq!(place(&a, 200, 40), Rect::new(400, 546, 600, 586));
        // At 150% the offset is 96 px.
        let a = Anchor {
            area: Rect::new(0, 0, 1000, 1000),
            dpi: 144,
        };
        assert_eq!(place(&a, 300, 60), Rect::new(350, 844, 650, 904));
        // A bubble wider than a small window stays inside it.
        let a = Anchor {
            area: Rect::new(0, 0, 100, 80),
            dpi: 96,
        };
        assert_eq!(place(&a, 200, 40), Rect::new(0, 0, 200, 40));
    }

    #[test]
    fn text_direction_from_the_first_strong_character() {
        assert!(is_rtl_text("המיקום אינו זמין"));
        assert!(is_rtl_text("123 שלום, world"));
        assert!(is_rtl_text("\"مرحبا\""));
        assert!(!is_rtl_text("Position not available"));
        assert!(!is_rtl_text("GPS: מיקום"));
        assert!(!is_rtl_text("42"));
        assert_eq!(TipMetrics::at(144).padding_x, 12);
        assert_eq!(TipMetrics::at(192).font_px, 24.0);
    }

    #[test]
    fn metrics_scale_and_fit() {
        let m = Metrics::for_anchor(&Anchor {
            area: Rect::new(0, 0, 1920, 1080),
            dpi: 192,
        });
        assert_eq!((m.padding_x, m.padding_y, m.max_text_width), (32, 24, 800));
        assert_eq!(m.font_px, 28.0);
        let m = Metrics::for_anchor(&Anchor {
            area: Rect::new(0, 0, 300, 400),
            dpi: 96,
        });
        assert_eq!(m.max_text_width, 300 - 48 - 32);
    }
}
