//! The toast bubble (ADR 0096) on the real desktop: shown at the bottom
//! center of its anchor, click-through and never activated, then hidden
//! after its duration; toasts follow one another. Its text is measured and
//! drawn alike: it wraps at the bubble's widest, never runs past the
//! padding, reads right to left for Hebrew, and scales with the DPI.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use andruna_compositor::geom::Rect;
use andruna_compositor::sys::toast::{
    BubbleWindow, Drawn, ToastPresenter, bubble_window, primary_anchor,
};
use andruna_compositor::sys::win;
use andruna_compositor::toast::{Anchor, BOTTOM_OFFSET_PX, Metrics, Toast, scale};

/// The tests look up the bubble window by class: one at a time.
static DESKTOP: Mutex<()> = Mutex::new(());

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

/// An anchor inside the primary work area, like a task window, at `dpi`.
fn anchor_at(dpi: Option<u32>) -> Anchor {
    let primary = primary_anchor();
    let area = primary.area;
    Anchor {
        area: Rect::new(
            area.left + 100,
            area.top + 100,
            area.left + 100 + area.width() / 2,
            area.top + 100 + area.height() / 2,
        ),
        dpi: dpi.unwrap_or(primary.dpi),
    }
}

#[test]
fn bubble_is_shown_placed_and_hidden() {
    let _g = DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    // Physical pixels, like the toast thread's.
    win::init_thread();
    let anchor = anchor_at(None);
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

/// Shows `text` and returns how it was drawn.
fn drawn(p: &ToastPresenter, text: &str, count: u64) -> Drawn {
    p.show(toast(text, 50));
    assert!(
        wait(Duration::from_secs(10), || {
            let s = p.shown();
            s.count == count && s.text == text
        }),
        "{text:?} was not drawn"
    );
    let d = p.shown().drawn;
    save(&d, count);
    d
}

/// With `ANDRUNA_TOAST_SHOTS=<dir>`, keeps each bubble as `toast-<n>.bmp`
/// there (over white), to look at.
fn save(d: &Drawn, n: u64) {
    let Some(dir) = std::env::var_os("ANDRUNA_TOAST_SHOTS") else {
        return;
    };
    let (w, h) = (d.size.width as u32, d.size.height as u32);
    let mut b = Vec::with_capacity(54 + (w * h * 4) as usize);
    let size = 54 + w * h * 4;
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&size.to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(-(h as i32)).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&[0; 24]);
    for &p in &d.pixels {
        // Premultiplied BGRA over white.
        let a = p >> 24;
        for shift in [0, 8, 16] {
            b.push((((p >> shift) & 0xff) + (255 - a)) as u8);
        }
        b.push(255);
    }
    let path = std::path::Path::new(&dir).join(format!("toast-{n}.bmp"));
    std::fs::write(path, b).unwrap();
}

/// The pixel at (x, y).
fn px(d: &Drawn, x: i32, y: i32) -> u32 {
    d.pixels[(y * d.size.width + x) as usize]
}

/// The bubble's inside in row `y`: from the first to the last pixel of its
/// background color (its outline and rounded ends are outside).
fn inside(d: &Drawn, y: i32) -> Option<(i32, i32)> {
    let bg = px(d, d.padding.0 / 2, d.size.height / 2);
    let w = d.size.width;
    let l = (0..w).find(|&x| px(d, x, y) == bg)?;
    let r = (0..w).rev().find(|&x| px(d, x, y) == bg)?;
    Some((l, r))
}

/// The leftmost and rightmost columns with text ink in rows `y0..y1`
/// (pixels inside the bubble that differ from its background).
fn ink(d: &Drawn, y0: i32, y1: i32) -> Option<(i32, i32)> {
    let bg = px(d, d.padding.0 / 2, d.size.height / 2);
    let mut r: Option<(i32, i32)> = None;
    for y in y0..y1 {
        let Some((a, b)) = inside(d, y) else { continue };
        for x in a + 1..b {
            if px(d, x, y) != bg {
                r = Some(r.map_or((x, x), |(l, h)| (l.min(x), h.max(x))));
            }
        }
    }
    r
}

/// Nothing of the text is drawn in the side padding: it is never clipped
/// by the bubble's edge, and the bubble holds all of it.
fn assert_inside(d: &Drawn, what: &str) {
    let (pad_x, pad_y) = d.padding;
    let (w, h) = (d.size.width, d.size.height);
    assert_eq!(d.pixels.len(), (w * h) as usize, "{what}");
    assert!(
        d.text.left >= pad_x - 1 && d.text.right <= w - pad_x + 1,
        "{what}: text {:?} in a bubble of {w} px with {pad_x} px of padding",
        d.text
    );
    let bg = px(d, pad_x / 2, h / 2);
    for y in pad_y..h - pad_y {
        let (a, b) = inside(d, y).expect("the bubble's row");
        for x in (a + 1..pad_x - 2).chain(w - pad_x + 2..b) {
            assert_eq!(px(d, x, y), bg, "{what}: ink at ({x}, {y}) in the padding");
        }
    }
    let (l, r) = ink(d, pad_y, h - pad_y).expect("the text is drawn");
    assert!(l >= pad_x - 2 && r < w - pad_x + 2, "{what}: ink {l}..{r}");
}

#[test]
fn text_fits_its_bubble() {
    let _g = DESKTOP.lock().unwrap_or_else(|e| e.into_inner());
    win::init_thread();
    let dpi = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(96));
    let d2 = dpi.clone();
    let p = ToastPresenter::start(Box::new(move |_| {
        anchor_at(Some(d2.load(std::sync::atomic::Ordering::SeqCst)))
    }))
    .unwrap();
    let metrics = |dpi| Metrics::for_anchor(&anchor_at(Some(dpi)));

    // The text an app showed clipped: one line, as wide as its text, the
    // same padding on both sides.
    let d = drawn(&p, "Position not available", 1);
    assert_inside(&d, "short");
    assert_eq!((d.lines, d.trimmed, d.rtl), (1, false, false));
    let m = metrics(96);
    assert_eq!(d.padding, (m.padding_x, m.padding_y));
    let (l, r) = ink(&d, 0, d.size.height).unwrap();
    assert!(
        (l - (d.size.width - 1 - r)).abs() <= 3,
        "not centered: ink {l}..{r} of {}",
        d.size.width
    );
    assert!(d.size.width < m.max_text_width, "{:?}", d.size);

    // Long text wraps at the widest and ends in an ellipsis after two
    // lines, as Android's text toast.
    let long = "This is a long message from an app that does not fit on one line \
                and goes on for long enough to need a third line, which a toast \
                does not have, so it ends with an ellipsis";
    let d = drawn(&p, long, 2);
    assert_inside(&d, "long");
    assert_eq!((d.lines, d.trimmed), (2, true));
    assert!(
        d.size.width <= m.max_text_width + 2 * m.padding_x
            && d.size.width >= m.max_text_width * 3 / 4,
        "{:?}",
        d.size
    );

    // Hebrew reads right to left: the shorter second line ends at the
    // right.
    let hebrew =
        "המיקום אינו זמין כרגע. נסו שוב בעוד כמה דקות, או בחרו מיקום ידנית בהגדרות האפליקציה";
    let d = drawn(&p, hebrew, 3);
    assert_inside(&d, "hebrew");
    assert!(d.rtl && d.lines == 2 && !d.trimmed, "{d:?}");
    let (pad_x, pad_y) = d.padding;
    let mid = d.size.height / 2;
    let (l1, r1) = ink(&d, pad_y, mid).unwrap();
    let (l2, r2) = ink(&d, mid, d.size.height - pad_y).unwrap();
    assert!(
        (r2 - r1).abs() <= 4 && l2 > l1 + 4 * pad_x,
        "line 1 ink {l1}..{r1}, line 2 {l2}..{r2}: not right-aligned"
    );

    // At 200% everything doubles; the text still fits.
    dpi.store(192, std::sync::atomic::Ordering::SeqCst);
    let d = drawn(&p, "Position not available", 4);
    assert_inside(&d, "200%");
    let m2 = metrics(192);
    assert_eq!(d.padding, (m2.padding_x, m2.padding_y));
    assert_eq!(d.padding, (2 * m.padding_x, 2 * m.padding_y));
    assert_eq!(d.lines, 1);
    let d = drawn(&p, long, 5);
    assert_inside(&d, "long at 200%");
    assert_eq!((d.lines, d.trimmed), (2, true));
}
