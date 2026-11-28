//! Android's `InputMessage` (frameworks/native/include/input/InputTransport.h),
//! the messages of an `InputChannel`, byte for byte.
//!
//! The compositor is the input dispatcher's end of each window's
//! `InputChannel` ([`crate::input_channel`]); the app's end is libinput's
//! `InputConsumer`, unmodified, under the framework's
//! `InputEventReceiver` (ADR 0053). Both ends run on the same machine with
//! the same byte order, so the messages are the C structures of
//! `InputTransport.h` as LP64 little-endian bytes: the `#[repr(C)]` types
//! below have the layout `StructLayout_test.cpp` checks on Android, with
//! compile-time assertions of every offset and size, and
//! [`encode`]/[`decode`] write and read them field by field (padding
//! zeroed, as `InputPublisher` sanitizes it).
//!
//! As on Android, a motion message carries only `pointerCount` pointers
//! (the size is `offsetof(pointers) + 144 * pointerCount`), and a message
//! whose size does not match its type is invalid.

use crate::input::{KeyEvent, MotionEvent, PointerCoords, PointerProperties};

/// `MAX_POINTERS` (Input.h).
pub const MAX_POINTERS: usize = 16;
/// `PointerCoords::MAX_AXES`.
pub const MAX_AXES: usize = 30;
/// `ui::LogicalDisplayId::DEFAULT`.
pub const DISPLAY_DEFAULT: i32 = 0;

/// `InputMessage::Type`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Key = 0,
    Motion = 1,
    Finished = 2,
    Focus = 3,
    Capture = 4,
    Drag = 5,
    Timeline = 6,
    TouchMode = 7,
}

impl Type {
    fn from_u32(v: u32) -> Option<Type> {
        Some(match v {
            0 => Type::Key,
            1 => Type::Motion,
            2 => Type::Finished,
            3 => Type::Focus,
            4 => Type::Capture,
            5 => Type::Drag,
            6 => Type::Timeline,
            7 => Type::TouchMode,
            _ => return None,
        })
    }
}

/// `InputMessage::Header`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Header {
    pub ty: u32,
    pub seq: u32,
}

/// `InputMessage::Body::Key`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyBody {
    pub event_id: i32,
    pub empty1: u32,
    pub event_time: i64,
    pub device_id: i32,
    pub source: i32,
    pub display_id: i32,
    pub hmac: [u8; 32],
    pub action: i32,
    pub flags: i32,
    pub key_code: i32,
    pub scan_code: i32,
    pub meta_state: i32,
    pub repeat_count: i32,
    pub empty2: u32,
    pub down_time: i64,
}

/// `PointerProperties` (Input.h): id and `ToolType` (an `int`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawPointerProperties {
    pub id: i32,
    pub tool_type: i32,
}

/// `PointerCoords` (Input.h): the axes present, their values packed in
/// axis order, and whether the sample was resampled.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawPointerCoords {
    pub bits: u64,
    pub values: [f32; MAX_AXES],
    pub is_resampled: u8,
    pub empty: [u8; 7],
}

impl Default for RawPointerCoords {
    fn default() -> Self {
        Self {
            bits: 0,
            values: [0.0; MAX_AXES],
            is_resampled: 0,
            empty: [0; 7],
        }
    }
}

/// `InputMessage::Body::Motion::Pointer`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPointer {
    pub properties: RawPointerProperties,
    pub coords: RawPointerCoords,
}

/// `InputMessage::Body::Motion`, up to `pointers`.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default)]
pub struct MotionHead {
    pub event_id: i32,
    pub pointer_count: u32,
    pub event_time: i64,
    pub device_id: i32,
    pub source: i32,
    pub display_id: i32,
    pub hmac: [u8; 32],
    pub action: i32,
    pub action_button: i32,
    pub flags: i32,
    pub meta_state: i32,
    pub button_state: i32,
    /// `MotionClassification` (a `uint8_t`).
    pub classification: u8,
    pub empty2: [u8; 3],
    pub edge_flags: i32,
    pub down_time: i64,
    pub dsdx: f32,
    pub dtdx: f32,
    pub dtdy: f32,
    pub dsdy: f32,
    pub tx: f32,
    pub ty: f32,
    pub x_precision: f32,
    pub y_precision: f32,
    pub x_cursor_position: f32,
    pub y_cursor_position: f32,
    pub dsdx_raw: f32,
    pub dtdx_raw: f32,
    pub dtdy_raw: f32,
    pub dsdy_raw: f32,
    pub tx_raw: f32,
    pub ty_raw: f32,
}

/// `InputMessage::Body::Motion` with all `MAX_POINTERS` pointers: the
/// size of the union (and of a receive buffer).
#[repr(C, align(8))]
pub struct MotionBody {
    pub head: MotionHead,
    pub pointers: [RawPointer; MAX_POINTERS],
}

#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default)]
pub struct FinishedBody {
    pub handled: u8,
    pub empty: [u8; 7],
    pub consume_time: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FocusBody {
    pub event_id: i32,
    pub has_focus: u8,
    pub empty: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CaptureBody {
    pub event_id: i32,
    pub pointer_capture_enabled: u8,
    pub empty: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DragBody {
    pub event_id: i32,
    pub x: f32,
    pub y: f32,
    pub is_exiting: u8,
    pub empty: [u8; 3],
}

/// `GraphicsTimeline`: GPU completed time, present time.
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, Default)]
pub struct TimelineBody {
    pub event_id: i32,
    pub empty: u32,
    pub graphics_timeline: [i64; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TouchModeBody {
    pub event_id: i32,
    pub is_in_touch_mode: u8,
    pub empty: [u8; 3],
}

/// The whole `InputMessage` (the largest message: a motion with
/// `MAX_POINTERS` pointers).
#[repr(C, align(8))]
pub struct InputMessage {
    pub header: Header,
    pub body: MotionBody,
}

macro_rules! check_offset {
    ($t:ty, $f:ident, $o:expr) => {
        assert!(core::mem::offset_of!($t, $f) == $o);
    };
}

// The layout StructLayout_test.cpp checks for Android (LP64).
const _: () = {
    assert!(core::mem::size_of::<Header>() == 8);
    assert!(core::mem::offset_of!(InputMessage, body) == 8);

    check_offset!(KeyBody, event_id, 0);
    check_offset!(KeyBody, event_time, 8);
    check_offset!(KeyBody, device_id, 16);
    check_offset!(KeyBody, source, 20);
    check_offset!(KeyBody, display_id, 24);
    check_offset!(KeyBody, hmac, 28);
    check_offset!(KeyBody, action, 60);
    check_offset!(KeyBody, flags, 64);
    check_offset!(KeyBody, key_code, 68);
    check_offset!(KeyBody, scan_code, 72);
    check_offset!(KeyBody, meta_state, 76);
    check_offset!(KeyBody, repeat_count, 80);
    check_offset!(KeyBody, down_time, 88);
    assert!(core::mem::size_of::<KeyBody>() == 96);

    check_offset!(MotionHead, event_id, 0);
    check_offset!(MotionHead, pointer_count, 4);
    check_offset!(MotionHead, event_time, 8);
    check_offset!(MotionHead, device_id, 16);
    check_offset!(MotionHead, source, 20);
    check_offset!(MotionHead, display_id, 24);
    check_offset!(MotionHead, hmac, 28);
    check_offset!(MotionHead, action, 60);
    check_offset!(MotionHead, action_button, 64);
    check_offset!(MotionHead, flags, 68);
    check_offset!(MotionHead, meta_state, 72);
    check_offset!(MotionHead, button_state, 76);
    check_offset!(MotionHead, classification, 80);
    check_offset!(MotionHead, empty2, 81);
    check_offset!(MotionHead, edge_flags, 84);
    check_offset!(MotionHead, down_time, 88);
    check_offset!(MotionHead, dsdx, 96);
    check_offset!(MotionHead, dtdx, 100);
    check_offset!(MotionHead, dtdy, 104);
    check_offset!(MotionHead, dsdy, 108);
    check_offset!(MotionHead, tx, 112);
    check_offset!(MotionHead, ty, 116);
    check_offset!(MotionHead, x_precision, 120);
    check_offset!(MotionHead, y_precision, 124);
    check_offset!(MotionHead, x_cursor_position, 128);
    check_offset!(MotionHead, y_cursor_position, 132);
    check_offset!(MotionHead, dsdx_raw, 136);
    check_offset!(MotionHead, dtdx_raw, 140);
    check_offset!(MotionHead, dtdy_raw, 144);
    check_offset!(MotionHead, dsdy_raw, 148);
    check_offset!(MotionHead, tx_raw, 152);
    check_offset!(MotionHead, ty_raw, 156);
    assert!(core::mem::size_of::<MotionHead>() == 160);
    check_offset!(MotionBody, pointers, 160);

    check_offset!(RawPointer, properties, 0);
    check_offset!(RawPointer, coords, 8);
    check_offset!(RawPointerCoords, bits, 0);
    check_offset!(RawPointerCoords, values, 8);
    check_offset!(RawPointerCoords, is_resampled, 128);
    assert!(core::mem::size_of::<RawPointerCoords>() == 136);
    assert!(core::mem::size_of::<RawPointer>() == 144);

    check_offset!(FocusBody, event_id, 0);
    check_offset!(FocusBody, has_focus, 4);
    check_offset!(FocusBody, empty, 5);
    check_offset!(CaptureBody, event_id, 0);
    check_offset!(CaptureBody, pointer_capture_enabled, 4);
    check_offset!(CaptureBody, empty, 5);
    check_offset!(DragBody, event_id, 0);
    check_offset!(DragBody, x, 4);
    check_offset!(DragBody, y, 8);
    check_offset!(DragBody, is_exiting, 12);
    check_offset!(DragBody, empty, 13);
    check_offset!(FinishedBody, handled, 0);
    check_offset!(FinishedBody, empty, 1);
    check_offset!(FinishedBody, consume_time, 8);
    check_offset!(TimelineBody, event_id, 0);
    check_offset!(TimelineBody, empty, 4);
    check_offset!(TimelineBody, graphics_timeline, 8);
    check_offset!(TouchModeBody, event_id, 0);
    check_offset!(TouchModeBody, is_in_touch_mode, 4);
    check_offset!(TouchModeBody, empty, 5);

    assert!(core::mem::size_of::<FinishedBody>() == 16);
    assert!(core::mem::size_of::<FocusBody>() == 8);
    assert!(core::mem::size_of::<CaptureBody>() == 8);
    assert!(core::mem::size_of::<DragBody>() == 16);
    assert!(core::mem::size_of::<TouchModeBody>() == 8);
    assert!(core::mem::size_of::<TimelineBody>() == 24);
    assert!(core::mem::size_of::<MotionBody>() == 2464);
    assert!(core::mem::size_of::<InputMessage>() == 2472);
};

/// The size of a motion message with `n` pointers.
pub const fn motion_size(n: usize) -> usize {
    8 + 160 + 144 * n
}

/// A decoded message.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Key {
        seq: u32,
        body: KeyFields,
    },
    Motion {
        seq: u32,
        head: MotionFields,
        pointers: Vec<RawPointer>,
    },
    /// The app's reply to event `seq`.
    Finished {
        seq: u32,
        handled: bool,
        consume_time: i64,
    },
    Focus {
        seq: u32,
        event_id: i32,
        has_focus: bool,
    },
    Capture {
        seq: u32,
        event_id: i32,
        enabled: bool,
    },
    Drag {
        seq: u32,
        event_id: i32,
        x: f32,
        y: f32,
        is_exiting: bool,
    },
    /// The app's frame timeline for input event `event_id` (from the
    /// framework's `reportTimeline`): GPU completed and present times.
    Timeline {
        seq: u32,
        event_id: i32,
        gpu_completed_time: i64,
        present_time: i64,
    },
    TouchMode {
        seq: u32,
        event_id: i32,
        is_in_touch_mode: bool,
    },
}

/// The fields of a key message (`KeyBody` without padding).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyFields {
    pub event_id: i32,
    pub event_time: i64,
    pub device_id: i32,
    pub source: i32,
    pub display_id: i32,
    pub hmac: [u8; 32],
    pub action: i32,
    pub flags: i32,
    pub key_code: i32,
    pub scan_code: i32,
    pub meta_state: i32,
    pub repeat_count: i32,
    pub down_time: i64,
}

/// The fields of a motion message before the pointers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MotionFields {
    pub event_id: i32,
    pub event_time: i64,
    pub device_id: i32,
    pub source: i32,
    pub display_id: i32,
    pub hmac: [u8; 32],
    pub action: i32,
    pub action_button: i32,
    pub flags: i32,
    pub meta_state: i32,
    pub button_state: i32,
    pub classification: u8,
    /// Window transform (`ui::Transform` as InputTransport sends it):
    /// dsdx, dtdx, dtdy, dsdy, tx, ty.
    pub transform: [f32; 6],
    pub x_precision: f32,
    pub y_precision: f32,
    pub x_cursor_position: f32,
    pub y_cursor_position: f32,
    /// Raw (display) transform.
    pub raw_transform: [f32; 6],
    pub down_time: i64,
}

impl MotionFields {
    /// The identity transform.
    pub const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Fewer than 8 bytes, or a size that does not match the type (as
    /// `InputMessage::isValid`).
    BadSize,
    UnknownType(u32),
    /// A motion with 0 or more than `MAX_POINTERS` pointers.
    BadPointerCount,
    /// A timeline whose present time is not after its GPU completed time.
    BadTimeline,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid InputMessage: {self:?}")
    }
}

impl std::error::Error for DecodeError {}

struct W(Vec<u8>);

impl W {
    fn new(len: usize) -> Self {
        W(vec![0u8; len])
    }
    fn put(&mut self, off: usize, b: &[u8]) {
        self.0[off..off + b.len()].copy_from_slice(b);
    }
    fn i32(&mut self, off: usize, v: i32) {
        self.put(off, &v.to_le_bytes());
    }
    fn u32(&mut self, off: usize, v: u32) {
        self.put(off, &v.to_le_bytes());
    }
    fn i64(&mut self, off: usize, v: i64) {
        self.put(off, &v.to_le_bytes());
    }
    fn f32(&mut self, off: usize, v: f32) {
        self.put(off, &v.to_le_bytes());
    }
}

struct R<'a>(&'a [u8]);

impl R<'_> {
    fn i32(&self, off: usize) -> i32 {
        i32::from_le_bytes(self.0[off..off + 4].try_into().unwrap_or_default())
    }
    fn u32(&self, off: usize) -> u32 {
        u32::from_le_bytes(self.0[off..off + 4].try_into().unwrap_or_default())
    }
    fn i64(&self, off: usize) -> i64 {
        i64::from_le_bytes(self.0[off..off + 8].try_into().unwrap_or_default())
    }
    fn u64(&self, off: usize) -> u64 {
        u64::from_le_bytes(self.0[off..off + 8].try_into().unwrap_or_default())
    }
    fn f32(&self, off: usize) -> f32 {
        f32::from_le_bytes(self.0[off..off + 4].try_into().unwrap_or_default())
    }
    fn hmac(&self, off: usize) -> [u8; 32] {
        self.0[off..off + 32].try_into().unwrap_or_default()
    }
}

/// Body offset.
const B: usize = 8;

fn size_of_type(t: Type) -> usize {
    use core::mem::size_of;
    8 + match t {
        Type::Key => size_of::<KeyBody>(),
        Type::Motion => 0,
        Type::Finished => size_of::<FinishedBody>(),
        Type::Focus => size_of::<FocusBody>(),
        Type::Capture => size_of::<CaptureBody>(),
        Type::Drag => size_of::<DragBody>(),
        Type::Timeline => size_of::<TimelineBody>(),
        Type::TouchMode => size_of::<TouchModeBody>(),
    }
}

fn header(w: &mut W, t: Type, seq: u32) {
    w.u32(0, t as u32);
    w.u32(4, seq);
}

/// The bytes of a message, as `InputChannel::sendMessage` sends them.
pub fn encode(m: &Message) -> Vec<u8> {
    use core::mem::offset_of;
    match m {
        Message::Key { seq, body: k } => {
            let mut w = W::new(size_of_type(Type::Key));
            header(&mut w, Type::Key, *seq);
            w.i32(B + offset_of!(KeyBody, event_id), k.event_id);
            w.i64(B + offset_of!(KeyBody, event_time), k.event_time);
            w.i32(B + offset_of!(KeyBody, device_id), k.device_id);
            w.i32(B + offset_of!(KeyBody, source), k.source);
            w.i32(B + offset_of!(KeyBody, display_id), k.display_id);
            w.put(B + offset_of!(KeyBody, hmac), &k.hmac);
            w.i32(B + offset_of!(KeyBody, action), k.action);
            w.i32(B + offset_of!(KeyBody, flags), k.flags);
            w.i32(B + offset_of!(KeyBody, key_code), k.key_code);
            w.i32(B + offset_of!(KeyBody, scan_code), k.scan_code);
            w.i32(B + offset_of!(KeyBody, meta_state), k.meta_state);
            w.i32(B + offset_of!(KeyBody, repeat_count), k.repeat_count);
            w.i64(B + offset_of!(KeyBody, down_time), k.down_time);
            w.0
        }
        Message::Motion {
            seq,
            head: h,
            pointers,
        } => {
            let n = pointers.len().min(MAX_POINTERS);
            let mut w = W::new(motion_size(n));
            header(&mut w, Type::Motion, *seq);
            w.i32(B + offset_of!(MotionHead, event_id), h.event_id);
            w.u32(B + offset_of!(MotionHead, pointer_count), n as u32);
            w.i64(B + offset_of!(MotionHead, event_time), h.event_time);
            w.i32(B + offset_of!(MotionHead, device_id), h.device_id);
            w.i32(B + offset_of!(MotionHead, source), h.source);
            w.i32(B + offset_of!(MotionHead, display_id), h.display_id);
            w.put(B + offset_of!(MotionHead, hmac), &h.hmac);
            w.i32(B + offset_of!(MotionHead, action), h.action);
            w.i32(B + offset_of!(MotionHead, action_button), h.action_button);
            w.i32(B + offset_of!(MotionHead, flags), h.flags);
            w.i32(B + offset_of!(MotionHead, meta_state), h.meta_state);
            w.i32(B + offset_of!(MotionHead, button_state), h.button_state);
            w.put(
                B + offset_of!(MotionHead, classification),
                &[h.classification],
            );
            w.i64(B + offset_of!(MotionHead, down_time), h.down_time);
            let t = B + offset_of!(MotionHead, dsdx);
            for (i, v) in h.transform.iter().enumerate() {
                w.f32(t + 4 * i, *v);
            }
            w.f32(B + offset_of!(MotionHead, x_precision), h.x_precision);
            w.f32(B + offset_of!(MotionHead, y_precision), h.y_precision);
            w.f32(
                B + offset_of!(MotionHead, x_cursor_position),
                h.x_cursor_position,
            );
            w.f32(
                B + offset_of!(MotionHead, y_cursor_position),
                h.y_cursor_position,
            );
            let t = B + offset_of!(MotionHead, dsdx_raw);
            for (i, v) in h.raw_transform.iter().enumerate() {
                w.f32(t + 4 * i, *v);
            }
            for (i, p) in pointers.iter().take(n).enumerate() {
                let o = B + 160 + 144 * i;
                w.i32(o, p.properties.id);
                w.i32(o + 4, p.properties.tool_type);
                w.put(o + 8, &p.coords.bits.to_le_bytes());
                for (j, v) in p.coords.values.iter().enumerate() {
                    w.f32(o + 16 + 4 * j, *v);
                }
                w.put(o + 8 + 128, &[p.coords.is_resampled]);
            }
            w.0
        }
        Message::Finished {
            seq,
            handled,
            consume_time,
        } => {
            let mut w = W::new(size_of_type(Type::Finished));
            header(&mut w, Type::Finished, *seq);
            w.put(B, &[u8::from(*handled)]);
            w.i64(B + 8, *consume_time);
            w.0
        }
        Message::Focus {
            seq,
            event_id,
            has_focus,
        } => small(Type::Focus, *seq, *event_id, *has_focus),
        Message::Capture {
            seq,
            event_id,
            enabled,
        } => small(Type::Capture, *seq, *event_id, *enabled),
        Message::TouchMode {
            seq,
            event_id,
            is_in_touch_mode,
        } => small(Type::TouchMode, *seq, *event_id, *is_in_touch_mode),
        Message::Drag {
            seq,
            event_id,
            x,
            y,
            is_exiting,
        } => {
            let mut w = W::new(size_of_type(Type::Drag));
            header(&mut w, Type::Drag, *seq);
            w.i32(B, *event_id);
            w.f32(B + 4, *x);
            w.f32(B + 8, *y);
            w.put(B + 12, &[u8::from(*is_exiting)]);
            w.0
        }
        Message::Timeline {
            seq,
            event_id,
            gpu_completed_time,
            present_time,
        } => {
            let mut w = W::new(size_of_type(Type::Timeline));
            header(&mut w, Type::Timeline, *seq);
            w.i32(B, *event_id);
            w.i64(B + 8, *gpu_completed_time);
            w.i64(B + 16, *present_time);
            w.0
        }
    }
}

fn small(t: Type, seq: u32, event_id: i32, flag: bool) -> Vec<u8> {
    let mut w = W::new(size_of_type(t));
    header(&mut w, t, seq);
    w.i32(B, event_id);
    w.put(B + 4, &[u8::from(flag)]);
    w.0
}

/// Reads a message with the checks of `InputMessage::isValid`.
pub fn decode(buf: &[u8]) -> Result<Message, DecodeError> {
    use core::mem::offset_of;
    if buf.len() < 8 {
        return Err(DecodeError::BadSize);
    }
    let r = R(buf);
    let tv = r.u32(0);
    let t = Type::from_u32(tv).ok_or(DecodeError::UnknownType(tv))?;
    let seq = r.u32(4);
    if t == Type::Motion {
        if buf.len() < motion_size(0) {
            return Err(DecodeError::BadSize);
        }
        let n = r.u32(B + offset_of!(MotionHead, pointer_count)) as usize;
        if n == 0 || n > MAX_POINTERS {
            return Err(DecodeError::BadPointerCount);
        }
        if buf.len() != motion_size(n) {
            return Err(DecodeError::BadSize);
        }
    } else if buf.len() != size_of_type(t) {
        return Err(DecodeError::BadSize);
    }
    let flag = |o: usize| buf[o] != 0;
    Ok(match t {
        Type::Key => Message::Key {
            seq,
            body: KeyFields {
                event_id: r.i32(B + offset_of!(KeyBody, event_id)),
                event_time: r.i64(B + offset_of!(KeyBody, event_time)),
                device_id: r.i32(B + offset_of!(KeyBody, device_id)),
                source: r.i32(B + offset_of!(KeyBody, source)),
                display_id: r.i32(B + offset_of!(KeyBody, display_id)),
                hmac: r.hmac(B + offset_of!(KeyBody, hmac)),
                action: r.i32(B + offset_of!(KeyBody, action)),
                flags: r.i32(B + offset_of!(KeyBody, flags)),
                key_code: r.i32(B + offset_of!(KeyBody, key_code)),
                scan_code: r.i32(B + offset_of!(KeyBody, scan_code)),
                meta_state: r.i32(B + offset_of!(KeyBody, meta_state)),
                repeat_count: r.i32(B + offset_of!(KeyBody, repeat_count)),
                down_time: r.i64(B + offset_of!(KeyBody, down_time)),
            },
        },
        Type::Motion => {
            let n = r.u32(B + offset_of!(MotionHead, pointer_count)) as usize;
            let tr = |o: usize| -> [f32; 6] { core::array::from_fn(|i| r.f32(o + 4 * i)) };
            let head = MotionFields {
                event_id: r.i32(B + offset_of!(MotionHead, event_id)),
                event_time: r.i64(B + offset_of!(MotionHead, event_time)),
                device_id: r.i32(B + offset_of!(MotionHead, device_id)),
                source: r.i32(B + offset_of!(MotionHead, source)),
                display_id: r.i32(B + offset_of!(MotionHead, display_id)),
                hmac: r.hmac(B + offset_of!(MotionHead, hmac)),
                action: r.i32(B + offset_of!(MotionHead, action)),
                action_button: r.i32(B + offset_of!(MotionHead, action_button)),
                flags: r.i32(B + offset_of!(MotionHead, flags)),
                meta_state: r.i32(B + offset_of!(MotionHead, meta_state)),
                button_state: r.i32(B + offset_of!(MotionHead, button_state)),
                classification: buf[B + offset_of!(MotionHead, classification)],
                transform: tr(B + offset_of!(MotionHead, dsdx)),
                x_precision: r.f32(B + offset_of!(MotionHead, x_precision)),
                y_precision: r.f32(B + offset_of!(MotionHead, y_precision)),
                x_cursor_position: r.f32(B + offset_of!(MotionHead, x_cursor_position)),
                y_cursor_position: r.f32(B + offset_of!(MotionHead, y_cursor_position)),
                raw_transform: tr(B + offset_of!(MotionHead, dsdx_raw)),
                down_time: r.i64(B + offset_of!(MotionHead, down_time)),
            };
            let pointers = (0..n)
                .map(|i| {
                    let o = B + 160 + 144 * i;
                    RawPointer {
                        properties: RawPointerProperties {
                            id: r.i32(o),
                            tool_type: r.i32(o + 4),
                        },
                        coords: RawPointerCoords {
                            bits: r.u64(o + 8),
                            values: core::array::from_fn(|j| r.f32(o + 16 + 4 * j)),
                            is_resampled: buf[o + 136],
                            empty: [0; 7],
                        },
                    }
                })
                .collect();
            Message::Motion {
                seq,
                head,
                pointers,
            }
        }
        Type::Finished => Message::Finished {
            seq,
            handled: flag(B),
            consume_time: r.i64(B + 8),
        },
        Type::Focus => Message::Focus {
            seq,
            event_id: r.i32(B),
            has_focus: flag(B + 4),
        },
        Type::Capture => Message::Capture {
            seq,
            event_id: r.i32(B),
            enabled: flag(B + 4),
        },
        Type::TouchMode => Message::TouchMode {
            seq,
            event_id: r.i32(B),
            is_in_touch_mode: flag(B + 4),
        },
        Type::Drag => Message::Drag {
            seq,
            event_id: r.i32(B),
            x: r.f32(B + 4),
            y: r.f32(B + 8),
            is_exiting: flag(B + 12),
        },
        Type::Timeline => {
            let gpu = r.i64(B + 8);
            let present = r.i64(B + 16);
            if present <= gpu {
                return Err(DecodeError::BadTimeline);
            }
            Message::Timeline {
                seq,
                event_id: r.i32(B),
                gpu_completed_time: gpu,
                present_time: present,
            }
        }
    })
}

/// The bit of `axis` in `PointerCoords::bits`: `BitSet64` numbers bits
/// from the most significant one (axis 0 is bit 63).
pub const fn axis_bit(axis: u32) -> u64 {
    0x8000_0000_0000_0000u64 >> axis
}

/// Android's `PointerCoords` from the compositor's: the axes present as
/// bits, their values packed in axis order. Axes past `MAX_AXES` or above
/// 63 are dropped (Android refuses them too).
pub fn raw_coords(c: &PointerCoords) -> RawPointerCoords {
    let mut out = RawPointerCoords::default();
    let mut n = 0;
    for &(axis, v) in c.axes() {
        if axis > 63 || n == MAX_AXES {
            continue;
        }
        // Android leaves an axis set to zero out of the bit set.
        if v == 0.0 {
            continue;
        }
        out.bits |= axis_bit(axis);
        out.values[n] = v;
        n += 1;
    }
    out
}

/// The compositor's `PointerCoords` from Android's.
pub fn coords_of(c: &RawPointerCoords) -> PointerCoords {
    let mut axes = Vec::new();
    let mut n = 0;
    for axis in 0..64u32 {
        if c.bits & axis_bit(axis) != 0 {
            axes.push((axis, c.values.get(n).copied().unwrap_or(0.0)));
            n += 1;
        }
    }
    PointerCoords::from_axes(axes)
}

/// A key message for `k`.
pub fn key_message(seq: u32, event_id: i32, k: &KeyEvent) -> Message {
    Message::Key {
        seq,
        body: KeyFields {
            event_id,
            event_time: k.event_time_ns,
            device_id: k.device_id,
            source: k.source as i32,
            display_id: DISPLAY_DEFAULT,
            hmac: [0; 32],
            action: k.action,
            flags: k.flags,
            key_code: k.key_code,
            scan_code: k.scan_code,
            meta_state: k.meta_state,
            repeat_count: k.repeat_count,
            down_time: k.down_time_ns,
        },
    }
}

/// The messages of a motion event: one per sample, oldest first, all with
/// the same event id, as the dispatcher publishes a batch; the consumer
/// joins samples of a `MOVE` into one `MotionEvent` with history
/// (`InputConsumer` batching). The window transform is the identity
/// (coordinates are window pixels); the raw transform adds the window's
/// position on the display.
pub fn motion_messages(first_seq: u32, event_id: i32, e: &MotionEvent) -> Vec<Message> {
    let props: Vec<RawPointerProperties> = e
        .pointers
        .iter()
        .map(|p: &PointerProperties| RawPointerProperties {
            id: p.id,
            tool_type: p.tool_type,
        })
        .collect();
    let mouse = e.pointers.first().is_some_and(|p| p.tool_type == 3);
    let mut raw = MotionFields::IDENTITY;
    raw[4] = e.raw_offset.0;
    raw[5] = e.raw_offset.1;
    let mut seq = first_seq;
    e.samples
        .iter()
        .map(|s| {
            let (cx, cy) = if mouse {
                s.coords
                    .first()
                    .map_or((f32::NAN, f32::NAN), |c| (c.x(), c.y()))
            } else {
                (f32::NAN, f32::NAN)
            };
            let m = Message::Motion {
                seq,
                head: MotionFields {
                    event_id,
                    event_time: s.event_time_ns,
                    device_id: e.device_id,
                    source: e.source as i32,
                    display_id: DISPLAY_DEFAULT,
                    hmac: [0; 32],
                    action: e.action,
                    action_button: e.action_button,
                    flags: e.flags,
                    meta_state: e.meta_state,
                    button_state: e.button_state,
                    classification: e.classification as u8,
                    transform: MotionFields::IDENTITY,
                    x_precision: 1.0,
                    y_precision: 1.0,
                    x_cursor_position: cx,
                    y_cursor_position: cy,
                    raw_transform: raw,
                    down_time: e.down_time_ns,
                },
                pointers: props
                    .iter()
                    .zip(s.coords.iter())
                    .map(|(p, c)| RawPointer {
                        properties: *p,
                        coords: raw_coords(c),
                    })
                    .collect(),
            };
            seq = seq.wrapping_add(1).max(1);
            m
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::android::{key, keycode, motion, source};
    use crate::input::MotionSample;

    #[test]
    fn sizes_match_android() {
        assert_eq!(motion_size(1), 8 + 304);
        let k = key_message(
            7,
            42,
            &KeyEvent {
                device_id: 1,
                source: source::KEYBOARD,
                action: key::ACTION_DOWN,
                flags: 0,
                key_code: keycode::UNKNOWN,
                scan_code: 30,
                meta_state: 0,
                repeat_count: 0,
                down_time_ns: 5,
                event_time_ns: 6,
            },
        );
        let b = encode(&k);
        assert_eq!(b.len(), 104);
        // type KEY, seq 7, eventId 42 at body offset 0, keyCode at 68.
        assert_eq!(&b[0..8], &[0, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(&b[8..12], &42i32.to_le_bytes());
        assert_eq!(&b[8 + 72..8 + 76], &30i32.to_le_bytes());
        assert_eq!(decode(&b).unwrap(), k);
        assert_eq!(
            encode(&Message::Finished {
                seq: 1,
                handled: true,
                consume_time: 3
            })
            .len(),
            24
        );
        assert_eq!(
            encode(&Message::Timeline {
                seq: 0,
                event_id: 1,
                gpu_completed_time: 1,
                present_time: 2
            })
            .len(),
            32
        );
        assert_eq!(
            encode(&Message::Focus {
                seq: 1,
                event_id: 1,
                has_focus: true
            })
            .len(),
            16
        );
    }

    #[test]
    fn motion_round_trip_with_samples() {
        let e = MotionEvent {
            device_id: 3,
            source: source::TOUCHSCREEN,
            action: motion::ACTION_MOVE,
            action_button: 0,
            flags: 0,
            meta_state: 0,
            button_state: 0,
            classification: 0,
            down_time_ns: 100,
            raw_offset: (10.0, 20.0),
            pointers: vec![
                PointerProperties {
                    id: 0,
                    tool_type: motion::TOOL_TYPE_FINGER,
                },
                PointerProperties {
                    id: 1,
                    tool_type: motion::TOOL_TYPE_FINGER,
                },
            ],
            samples: (0..3)
                .map(|i| MotionSample {
                    event_time_ns: 200 + i,
                    coords: vec![
                        PointerCoords::xy(1.0 + i as f32, 2.0).with(motion::AXIS_PRESSURE, 0.5),
                        PointerCoords::xy(3.0, 4.0 + i as f32),
                    ],
                })
                .collect(),
        };
        let msgs = motion_messages(10, 99, &e);
        assert_eq!(msgs.len(), 3);
        for (i, m) in msgs.iter().enumerate() {
            let b = encode(m);
            assert_eq!(b.len(), motion_size(2));
            let d = decode(&b).unwrap();
            // Byte equality (the cursor position is NaN for touch).
            assert_eq!(encode(&d), b);
            let Message::Motion {
                seq,
                head,
                pointers,
            } = d
            else {
                panic!()
            };
            assert_eq!(seq, 10 + i as u32);
            assert_eq!(head.event_time, 200 + i as i64);
            assert_eq!(head.raw_transform[4], 10.0);
            assert!(head.x_cursor_position.is_nan());
            assert_eq!(pointers[0].coords.bits, 0xE000_0000_0000_0000);
            assert_eq!(coords_of(&pointers[0].coords).x(), 1.0 + i as f32);
            assert_eq!(
                coords_of(&pointers[0].coords).get(motion::AXIS_PRESSURE),
                0.5
            );
        }
    }

    #[test]
    fn invalid_messages() {
        assert_eq!(decode(&[0; 4]), Err(DecodeError::BadSize));
        let mut b = encode(&Message::Focus {
            seq: 1,
            event_id: 2,
            has_focus: true,
        });
        b[0] = 9;
        assert_eq!(decode(&b), Err(DecodeError::UnknownType(9)));
        let mut b = encode(&Message::Finished {
            seq: 1,
            handled: false,
            consume_time: 0,
        });
        b.push(0);
        assert_eq!(decode(&b), Err(DecodeError::BadSize));
        let b = encode(&Message::Timeline {
            seq: 0,
            event_id: 1,
            gpu_completed_time: 5,
            present_time: 5,
        });
        assert_eq!(decode(&b), Err(DecodeError::BadTimeline));
        let mut m = vec![0u8; motion_size(1)];
        m[0] = 1;
        assert_eq!(decode(&m), Err(DecodeError::BadPointerCount));
        m[8 + 4] = 2;
        assert_eq!(decode(&m), Err(DecodeError::BadSize));
        // Every truncation of a motion is refused, never a panic.
        let full = encode(
            &motion_messages(
                1,
                1,
                &MotionEvent {
                    device_id: 2,
                    source: source::MOUSE,
                    action: motion::ACTION_HOVER_MOVE,
                    action_button: 0,
                    flags: 0,
                    meta_state: 0,
                    button_state: 0,
                    classification: 0,
                    down_time_ns: 0,
                    raw_offset: (0.0, 0.0),
                    pointers: vec![PointerProperties {
                        id: 0,
                        tool_type: motion::TOOL_TYPE_MOUSE,
                    }],
                    samples: vec![MotionSample {
                        event_time_ns: 1,
                        coords: vec![PointerCoords::xy(5.0, 6.0)],
                    }],
                },
            )[0],
        );
        for n in 0..full.len() {
            assert!(decode(&full[..n]).is_err());
        }
    }
}
