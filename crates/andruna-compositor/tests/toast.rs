//! The toast bubble (ADR 0096) on the real desktop: shown at the bottom
//! center of its anchor, click-through and never activated, then hidden
//! after its duration; toasts follow one another.

use std::time::{Duration, Instant};

use andruna_compositor::geom::Rect;
use andruna_compositor::sys::toast::{BubbleWindow, ToastPresenter, bubble_window, primary_anchor};
use andruna_compositor::sys::win;
use andruna_compositor::toast::{Anchor, BOTTOM_OFFSET_PX, Toast, scale};

fn wait(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn toast(text: &str, ms: u64) -> Toast {
    Toast {
        package: "org.andruna.test".into(),
        text: text.into(),
        duration: Duration::from_millis(ms),
    }
}

#[test]
fn bubble_is_shown_placed_and_hidden() {
    // Physical pixels, like the toast thread's.
    win::init_thread();
    let primary = primary_anchor();
    // An anchor inside the primary work area, like a task window.
    let area = primary.area;
    let anchor = Anchor {
        area: Rect::new(
            area.left + 100,
            area.top + 100,
            area.left + 100 + area.width() / 2,
            area.top + 100 + area.height() / 2,
        ),
        dpi: primary.dpi,
    };
    let p = ToastPresenter::start(Box::new(move |_| anchor)).unwrap();
    p.show(toast("Saved", 600));
    p.show(toast("Second toast, a little longer", 300));

    let mut seen: Option<BubbleWindow> = None;
    assert!(
        wait(Duration::from_secs(5), || {
            seen = bubble_window().filter(|b| b.visible);
            seen.is_some()
        }),
        "the bubble did not appear"
    );
    let b = seen.unwrap();
    assert!(b.click_through && b.no_activate && !b.foreground, "{b:?}");
    // Bottom center of the anchor, 64 px (scaled) above its bottom.
    let r = b.rect;
    assert_eq!(
        r.bottom,
        anchor.area.bottom - scale(BOTTOM_OFFSET_PX, anchor.dpi),
        "{r:?}"
    );
    let center = (anchor.area.left + anchor.area.right) / 2;
    assert!(((r.left + r.right) / 2 - center).abs() <= 1, "{r:?}");
    assert!(r.width() > r.height() && r.height() > 0, "{r:?}");
    assert_eq!(p.shown().text, "Saved");

    // The second toast follows the first.
    assert!(
        wait(Duration::from_secs(5), || p
            .shown()
            .text
            .starts_with("Second")),
        "the second toast did not follow"
    );
    assert_eq!(p.shown().count, 2);
    // Then the bubble goes.
    assert!(
        wait(Duration::from_secs(5), || bubble_window()
            .is_some_and(|b| !b.visible)),
        "the bubble did not hide"
    );
    // The window is hidden first, then the presenter's state follows.
    assert!(
        wait(Duration::from_secs(5), || !p.shown().visible),
        "the presenter still shows the bubble"
    );
}
