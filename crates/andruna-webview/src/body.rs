//! Response bodies the Java side streams to WebView2.
//!
//! An answer to a `resource` event carries the first part of its body;
//! when the body is longer, the rest follows in `resourceData` chunks that
//! go straight into the body's buffer ([`data`]), never through the UI
//! thread. WebView2 reads the body through an `IStream` ([`stream`]) that
//! waits for chunks as they arrive. The buffer holds at most [`LIMIT`]
//! bytes: a chunk beyond it waits on the Java thread that sends it until
//! WebView2 has read enough, so a large body is never held whole.
//!
//! The `IStream` implementation is this module's FFI wrapper.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::{
    E_FAIL, E_NOTIMPL, E_POINTER, S_FALSE, S_OK, STG_E_ACCESSDENIED, STG_E_INVALIDFUNCTION,
};
use windows::Win32::System::Com::{
    ISequentialStream_Impl, IStream, IStream_Impl, LOCKTYPE, STATFLAG, STATSTG, STGC, STREAM_SEEK,
    STREAM_SEEK_CUR, STREAM_SEEK_SET,
};
use windows::core::HRESULT;
use windows_core::implement;

/// The most a body buffers before its sender waits.
pub const LIMIT: usize = 4 << 20;

/// How long a reader waits for the next chunk before it fails the body.
const READ_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Default)]
struct State {
    chunks: VecDeque<Vec<u8>>,
    /// Bytes of the first chunk already read.
    offset: usize,
    buffered: usize,
    /// Bytes handed to the reader.
    read: u64,
    /// The sender sent everything.
    end: bool,
    /// The sender failed: the reader gets an error after the buffered part.
    failed: bool,
    /// The reader is gone (WebView2 released the stream or the request
    /// ended): the sender stops.
    closed: bool,
}

/// A body's buffer, shared by its sender and its stream.
#[derive(Default)]
pub struct Body {
    state: Mutex<State>,
    changed: Condvar,
}

impl Body {
    /// A body whose whole content is `data`.
    pub fn complete(data: Vec<u8>) -> Arc<Body> {
        let b = Arc::new(Body::default());
        b.push(data, true, false);
        b
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds a chunk (waiting while the buffer is full); false when the
    /// reader is gone.
    pub fn push(&self, data: Vec<u8>, end: bool, failed: bool) -> bool {
        let mut s = self.lock();
        while !s.closed && s.buffered >= LIMIT {
            s = self
                .changed
                .wait_timeout(s, Duration::from_secs(1))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        if s.closed {
            return false;
        }
        if !data.is_empty() {
            s.buffered += data.len();
            s.chunks.push_back(data);
        }
        s.end |= end;
        s.failed |= failed;
        self.changed.notify_all();
        true
    }

    /// The reader is gone.
    pub fn close(&self) {
        let mut s = self.lock();
        s.closed = true;
        s.chunks.clear();
        s.buffered = 0;
        self.changed.notify_all();
    }

    /// Whether every byte is buffered (the size is known).
    fn size(&self) -> Option<u64> {
        let s = self.lock();
        s.end.then_some(s.read + s.buffered as u64)
    }

    /// Fills `buf` (waiting for chunks) until it is full or the body ends;
    /// the number of bytes, or `None` when the sender failed or stalled.
    fn read(&self, buf: &mut [u8]) -> Option<usize> {
        let mut s = self.lock();
        let mut done = 0;
        while done < buf.len() {
            if !s.chunks.is_empty() {
                let off = s.offset;
                let (n, front_len) = {
                    let front = &s.chunks[0];
                    let n = (front.len() - off).min(buf.len() - done);
                    buf[done..done + n].copy_from_slice(&front[off..off + n]);
                    (n, front.len())
                };
                done += n;
                s.offset += n;
                s.buffered -= n;
                s.read += n as u64;
                if s.offset == front_len {
                    s.chunks.pop_front();
                    s.offset = 0;
                }
                self.changed.notify_all();
                continue;
            }
            if s.end {
                return (!s.failed).then_some(done);
            }
            if s.closed {
                return None;
            }
            let (g, t) = self
                .changed
                .wait_timeout(s, READ_TIMEOUT)
                .unwrap_or_else(|e| e.into_inner());
            s = g;
            if t.timed_out() && s.chunks.is_empty() && !s.end {
                return None;
            }
        }
        Some(done)
    }
}

/// A body a test or the Java side refers to in a command (`Debug` and
/// `PartialEq` for [`crate::proto::Command`]).
#[derive(Clone, Default)]
pub struct BodyRef(pub Option<Arc<Body>>);

impl std::fmt::Debug for BodyRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Body" } else { "None" })
    }
}

impl PartialEq for BodyRef {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

/// Bodies whose chunks are still coming, by the answer's token.
fn open() -> &'static Mutex<HashMap<u64, Arc<Body>>> {
    static OPEN: OnceLock<Mutex<HashMap<u64, Arc<Body>>>> = OnceLock::new();
    OPEN.get_or_init(Default::default)
}

/// Starts a body whose first chunk is `first` and whose rest follows with
/// [`data`] under `token`.
pub fn start(token: u64, first: Vec<u8>) -> Arc<Body> {
    let b = Arc::new(Body::default());
    b.push(first, false, false);
    open()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(token, b.clone());
    b
}

/// A chunk of the body of `token` (the last one when `end`; `failed`: the
/// sender could not read the rest). False when the reader is gone or the
/// body is unknown: the sender stops.
pub fn data(token: u64, chunk: Vec<u8>, end: bool, failed: bool) -> bool {
    let b = open()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&token)
        .cloned();
    let Some(b) = b else { return false };
    let ok = b.push(chunk, end, failed);
    if end || !ok {
        open()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&token);
    }
    ok
}

/// An `IStream` that reads `body`; dropping it closes the body.
pub fn stream(body: Arc<Body>) -> IStream {
    BodyStream { body }.into()
}

#[implement(IStream)]
struct BodyStream {
    body: Arc<Body>,
}

impl Drop for BodyStream {
    fn drop(&mut self) {
        self.body.close();
    }
}

impl ISequentialStream_Impl for BodyStream_Impl {
    fn Read(&self, pv: *mut core::ffi::c_void, cb: u32, pcbread: *mut u32) -> HRESULT {
        if pv.is_null() {
            return E_POINTER;
        }
        // SAFETY: the caller gives `cb` writable bytes at `pv`.
        let buf = unsafe { std::slice::from_raw_parts_mut(pv as *mut u8, cb as usize) };
        let r = self.body.read(buf);
        if !pcbread.is_null() {
            // SAFETY: a valid out pointer when not null.
            unsafe { *pcbread = r.unwrap_or(0) as u32 };
        }
        match r {
            Some(n) if n == cb as usize => S_OK,
            Some(_) => S_FALSE,
            None => E_FAIL,
        }
    }

    fn Write(&self, _pv: *const core::ffi::c_void, _cb: u32, _pcbwritten: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for BodyStream_Impl {
    fn Seek(&self, d: i64, origin: STREAM_SEEK, newpos: *mut u64) -> windows::core::Result<()> {
        // Only the current position can be asked for: the body is read
        // once, front to back.
        let pos = self.body.lock().read;
        let ok = match origin {
            STREAM_SEEK_SET => d >= 0 && d as u64 == pos,
            STREAM_SEEK_CUR => d == 0,
            _ => false,
        };
        if !ok {
            return Err(STG_E_INVALIDFUNCTION.into());
        }
        if !newpos.is_null() {
            // SAFETY: a valid out pointer when not null.
            unsafe { *newpos = pos };
        }
        Ok(())
    }
    fn SetSize(&self, _: u64) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn CopyTo(
        &self,
        _: windows::core::Ref<IStream>,
        _: u64,
        _: *mut u64,
        _: *mut u64,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Commit(&self, _: &STGC) -> windows::core::Result<()> {
        Ok(())
    }
    fn Revert(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn LockRegion(&self, _: u64, _: u64, _: &LOCKTYPE) -> windows::core::Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }
    fn UnlockRegion(&self, _: u64, _: u64, _: u32) -> windows::core::Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }
    fn Stat(&self, st: *mut STATSTG, _: &STATFLAG) -> windows::core::Result<()> {
        if st.is_null() {
            return Err(E_POINTER.into());
        }
        // The size is known once every chunk arrived.
        let Some(size) = self.body.size() else {
            return Err(E_NOTIMPL.into());
        };
        // SAFETY: a valid out pointer; the name is left null.
        unsafe {
            *st = STATSTG {
                r#type: 2, // STGTY_STREAM
                cbSize: size,
                ..Default::default()
            };
        }
        Ok(())
    }
    fn Clone(&self) -> windows::core::Result<IStream> {
        Err(E_NOTIMPL.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_arrive_in_order_and_the_reader_waits() {
        let b = start(9001, b"abc".to_vec());
        let r = b.clone();
        let t = std::thread::spawn(move || {
            let mut buf = [0u8; 8];
            let n = r.read(&mut buf).unwrap();
            buf[..n].to_vec()
        });
        std::thread::sleep(Duration::from_millis(50));
        assert!(data(9001, b"defg".to_vec(), false, false));
        assert!(data(9001, b"h".to_vec(), true, false));
        assert_eq!(t.join().unwrap(), b"abcdefgh");
        // The body is no longer open.
        assert!(!data(9001, b"x".to_vec(), true, false));
        let mut buf = [0u8; 4];
        assert_eq!(b.read(&mut buf), Some(0));
        assert_eq!(b.size(), Some(8));
    }

    #[test]
    fn a_failed_sender_fails_the_reader_after_the_buffered_part() {
        let b = start(9002, b"ab".to_vec());
        assert!(data(9002, Vec::new(), true, true));
        let mut buf = [0u8; 2];
        assert_eq!(b.read(&mut buf), Some(2));
        assert_eq!(b.read(&mut buf), None);
    }

    #[test]
    fn a_closed_body_stops_its_sender() {
        let b = start(9003, Vec::new());
        b.close();
        assert!(!data(9003, b"x".to_vec(), false, false));
    }

    #[test]
    fn a_full_buffer_waits_for_the_reader() {
        let b = start(9004, vec![1u8; LIMIT]);
        let sent = std::thread::spawn(|| data(9004, vec![2u8; 10], true, false));
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            !sent.is_finished(),
            "the sender waits while the buffer is full"
        );
        let mut buf = vec![0u8; LIMIT];
        assert_eq!(b.read(&mut buf), Some(LIMIT));
        assert!(sent.join().unwrap());
        let mut rest = [0u8; 16];
        assert_eq!(b.read(&mut rest), Some(10));
        assert_eq!(&rest[..10], &[2u8; 10]);
    }

    #[test]
    fn the_stream_reads_the_body() {
        let s = stream(Body::complete(b"hello".to_vec()));
        let mut buf = [0u8; 8];
        let mut n = 0u32;
        // SAFETY: a valid buffer and out pointer.
        let hr = unsafe { s.Read(buf.as_mut_ptr().cast(), 8, Some(&mut n)) };
        assert_eq!(hr, S_FALSE);
        assert_eq!(&buf[..n as usize], b"hello");
    }
}
