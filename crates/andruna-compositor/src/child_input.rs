//! Input for a task window's further windows (dialogs, popups, menus;
//! ADR 0108).
//!
//! The task window's main `InputChannel` (ADR 0053) belongs to the
//! activity's window. Each further window has a channel of its own, bound
//! to its frame (in the task window's pixels), its z order and the flags
//! that decide what Android's InputDispatcher sends it:
//!
//! - **Pointer gestures** go to the topmost window whose frame contains the
//!   pointer at `DOWN` and stay with it until `UP` or `CANCEL`. A
//!   touch-modal window (no `FLAG_NOT_TOUCH_MODAL`: a dialog) also takes
//!   the gestures that start outside its frame, so the windows below it
//!   get none (a dialog cancels itself on a touch outside when asked to).
//!   Hover and scroll go to the window under the pointer the same way.
//! - **`ACTION_OUTSIDE`**: a window with `FLAG_WATCH_OUTSIDE_TOUCH` (a
//!   popup) gets one when a gesture starts outside it, which dismisses it.
//! - **Keys** go to the topmost focusable window (no
//!   `FLAG_NOT_FOCUSABLE`), else to the main window; so does the task
//!   window's focus.
//!
//! Each window gets coordinates in its own frame: the event is moved by
//! the frame's origin and its raw transform by the opposite, so raw
//! coordinates stay the display's.

use crate::android::motion;
use crate::geom::Rect;
use crate::input::MotionEvent;

/// What a further window asked for (WindowManager.LayoutParams flags).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChildFlags {
    /// No `FLAG_NOT_TOUCH_MODAL`: takes every gesture of the task window.
    pub touch_modal: bool,
    /// No `FLAG_NOT_FOCUSABLE`: takes keys and focus.
    pub focusable: bool,
    /// `FLAG_WATCH_OUTSIDE_TOUCH`: told of gestures that start outside it.
    pub watch_outside: bool,
}

/// A further window's place: its frame in the task window's pixels (the
/// window's content, without its surface insets) and its z order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub frame: Rect,
    pub z: i32,
    pub flags: ChildFlags,
}

/// Where an event goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The task window's main channel (the activity's window).
    Main,
    /// The further window with this channel id.
    Child(u64),
}

fn contains(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.left as f32 && x < r.right as f32 && y >= r.top as f32 && y < r.bottom as f32
}

/// Topmost first.
fn by_z<'a>(placed: &'a [(u64, Placement)]) -> Vec<&'a (u64, Placement)> {
    let mut v: Vec<&(u64, Placement)> = placed.iter().collect();
    v.sort_by(|a, b| b.1.z.cmp(&a.1.z).then(b.0.cmp(&a.0)));
    v
}

/// The window a gesture starting at (`x`, `y`) goes to, and the windows
/// that get an `ACTION_OUTSIDE` for it.
pub fn pick(placed: &[(u64, Placement)], x: f32, y: f32) -> (Target, Vec<u64>) {
    let mut outside = Vec::new();
    for (id, p) in by_z(placed) {
        if contains(&p.frame, x, y) {
            return (Target::Child(*id), outside);
        }
        if p.flags.touch_modal {
            return (Target::Child(*id), outside);
        }
        if p.flags.watch_outside {
            outside.push(*id);
        }
    }
    (Target::Main, outside)
}

/// The window keys and focus go to.
pub fn key_target(placed: &[(u64, Placement)]) -> Target {
    by_z(placed)
        .into_iter()
        .find(|(_, p)| p.flags.focusable)
        .map_or(Target::Main, |(id, _)| Target::Child(*id))
}

/// Whether the event starts a gesture (or is a pointer event without one:
/// hover, scroll), so its target is picked again.
pub fn starts_gesture(e: &MotionEvent) -> bool {
    matches!(
        e.action_masked(),
        motion::ACTION_DOWN
            | motion::ACTION_HOVER_ENTER
            | motion::ACTION_HOVER_MOVE
            | motion::ACTION_HOVER_EXIT
            | motion::ACTION_SCROLL
    )
}

/// Whether the event ends its gesture.
pub fn ends_gesture(e: &MotionEvent) -> bool {
    matches!(e.action_masked(), motion::ACTION_UP | motion::ACTION_CANCEL)
}

/// The position of the event's acting pointer (its current sample).
pub fn position(e: &MotionEvent) -> Option<(f32, f32)> {
    let c = e.current();
    let p = c.get(e.action_index()).or_else(|| c.first())?;
    Some((p.x(), p.y()))
}

/// The event in a window whose frame starts at (`dx`, `dy`) of the task
/// window: coordinates moved by the origin, raw coordinates kept.
pub fn translated(e: &MotionEvent, dx: f32, dy: f32) -> MotionEvent {
    let mut t = e.clone();
    for s in &mut t.samples {
        for c in &mut s.coords {
            let (x, y) = (c.x(), c.y());
            c.set(motion::AXIS_X, x - dx);
            c.set(motion::AXIS_Y, y - dy);
        }
    }
    t.raw_offset = (e.raw_offset.0 + dx, e.raw_offset.1 + dy);
    t
}

/// The `ACTION_OUTSIDE` a watching window gets for a gesture that starts
/// outside it (as InputDispatcher: the event's first pointer, coordinates
/// in that window).
pub fn outside(e: &MotionEvent, dx: f32, dy: f32) -> MotionEvent {
    let mut t = translated(e, dx, dy);
    t.action = motion::ACTION_OUTSIDE;
    t.pointers.truncate(1);
    for s in &mut t.samples {
        s.coords.truncate(1);
    }
    if let Some(last) = t.samples.pop() {
        t.samples = vec![last];
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::android::source;
    use crate::input::{MotionSample, PointerCoords, PointerProperties};

    fn placed(
        id: u64,
        l: i32,
        t: i32,
        r: i32,
        b: i32,
        z: i32,
        flags: ChildFlags,
    ) -> (u64, Placement) {
        (
            id,
            Placement {
                frame: Rect::new(l, t, r, b),
                z,
                flags,
            },
        )
    }

    const DIALOG: ChildFlags = ChildFlags {
        touch_modal: true,
        focusable: true,
        watch_outside: false,
    };
    const POPUP: ChildFlags = ChildFlags {
        touch_modal: false,
        focusable: false,
        watch_outside: true,
    };

    #[test]
    fn gestures_go_to_the_topmost_window_under_the_pointer() {
        let w = [placed(1, 100, 100, 300, 200, 1, POPUP)];
        assert_eq!(pick(&w, 150.0, 150.0), (Target::Child(1), vec![]));
        // Outside the popup: the activity, and the popup is told.
        assert_eq!(pick(&w, 10.0, 10.0), (Target::Main, vec![1]));
        // Right and bottom edges are outside.
        assert_eq!(pick(&w, 300.0, 150.0).0, Target::Main);
        let w = [
            placed(1, 0, 0, 400, 400, 1, DIALOG),
            placed(2, 50, 50, 150, 100, 2, POPUP),
        ];
        assert_eq!(pick(&w, 60.0, 60.0), (Target::Child(2), vec![]));
        assert_eq!(pick(&w, 300.0, 300.0), (Target::Child(1), vec![2]));
    }

    #[test]
    fn a_touch_modal_window_takes_gestures_outside_it() {
        let w = [placed(1, 100, 100, 300, 200, 1, DIALOG)];
        assert_eq!(pick(&w, 10.0, 10.0), (Target::Child(1), vec![]));
        assert_eq!(pick(&[], 10.0, 10.0), (Target::Main, vec![]));
    }

    #[test]
    fn keys_go_to_the_topmost_focusable_window() {
        assert_eq!(key_target(&[]), Target::Main);
        let w = [
            placed(1, 0, 0, 10, 10, 1, DIALOG),
            placed(2, 0, 0, 10, 10, 2, POPUP),
        ];
        assert_eq!(key_target(&w), Target::Child(1));
        assert_eq!(key_target(&w[1..]), Target::Main);
    }

    fn event(action: i32, x: f32, y: f32) -> MotionEvent {
        MotionEvent {
            device_id: 1,
            source: source::TOUCHSCREEN,
            action,
            action_button: 0,
            flags: 0,
            meta_state: 0,
            button_state: 0,
            classification: 0,
            down_time_ns: 0,
            raw_offset: (5.0, 7.0),
            pointers: vec![PointerProperties {
                id: 0,
                tool_type: 1,
            }],
            samples: vec![MotionSample {
                event_time_ns: 1,
                coords: vec![PointerCoords::xy(x, y)],
            }],
        }
    }

    #[test]
    fn events_are_moved_into_the_window() {
        let e = event(motion::ACTION_DOWN, 150.0, 120.0);
        assert!(starts_gesture(&e) && !ends_gesture(&e));
        assert_eq!(position(&e), Some((150.0, 120.0)));
        let t = translated(&e, 100.0, 100.0);
        assert_eq!(position(&t), Some((50.0, 20.0)));
        // Raw coordinates (raw offset + coordinates) do not change.
        assert_eq!(t.raw_offset, (105.0, 107.0));
        let o = outside(&e, 100.0, 100.0);
        assert_eq!(o.action, motion::ACTION_OUTSIDE);
        assert!(ends_gesture(&event(motion::ACTION_CANCEL, 0.0, 0.0)));
    }
}
