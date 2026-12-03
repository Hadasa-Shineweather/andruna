//! Reading a guest's media source from host threads.
//!
//! An extractor's data is the app's: a file descriptor range, a
//! `MediaDataSource`, or an HTTP stream the app's own networking opens.
//! Host threads (Media Foundation's work queues, the extractor's worker)
//! never call guest code. Instead the guest thread that calls an extractor
//! function serves the reads: the host function returns a read request
//! (offset, length) instead of finishing, the guest reads its source and
//! hands the bytes back, and so on until the operation finishes (see
//! `andruna_extractor_call` in `aosp/guest/media/andruna_codec.h`).
//!
//! [`Pump`] is the meeting point: [`Pump::read_at`] blocks a host thread
//! until the guest supplies the bytes; [`Pump::wait`] gives the guest the
//! next request or the operation's result. Reads are served one at a time,
//! in the order asked. [`Source`] adds a read-ahead block and a position,
//! for the readers on top (an `IStream` for Media Foundation, `Read +
//! Seek` for the Ogg demuxer).

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex};

use crate::errno;

/// What the guest is to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The operation finished with this result.
    Done(i32),
    /// Read `len` bytes at `offset` and supply them.
    Read { offset: u64, len: u32 },
}

#[derive(Default)]
struct State {
    request: Option<(u64, u32)>,
    handed: bool,
    reply: Option<Result<Vec<u8>, i32>>,
    done: Option<i32>,
    closed: bool,
}

/// The meeting point of host reads and the guest that serves them.
#[derive(Default)]
pub struct Pump {
    st: Mutex<State>,
    cv: Condvar,
}

impl Pump {
    pub fn new() -> Arc<Pump> {
        Arc::new(Pump::default())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait_on<'a>(&self, g: std::sync::MutexGuard<'a, State>) -> std::sync::MutexGuard<'a, State> {
        self.cv.wait(g).unwrap_or_else(|e| e.into_inner())
    }

    /// Host side: reads `len` bytes at `offset` from the guest's source.
    /// Fewer bytes mean the end of the source. Blocks until the guest
    /// answers or the pump is closed (`EIO`).
    pub fn read_at(&self, offset: u64, len: u32) -> Result<Vec<u8>, i32> {
        let mut g = self.lock();
        while g.request.is_some() && !g.closed {
            g = self.wait_on(g);
        }
        if g.closed {
            return Err(errno::EIO);
        }
        g.request = Some((offset, len));
        g.handed = false;
        g.reply = None;
        self.cv.notify_all();
        while g.reply.is_none() && !g.closed {
            g = self.wait_on(g);
        }
        let r = g.reply.take().unwrap_or(Err(errno::EIO));
        g.request = None;
        g.handed = false;
        self.cv.notify_all();
        r
    }

    /// Host side: the operation the guest waits for finished.
    pub fn finish(&self, result: i32) {
        let mut g = self.lock();
        g.done = Some(result);
        self.cv.notify_all();
    }

    /// Guest side: the next request, or the operation's result.
    pub fn wait(&self) -> Event {
        let mut g = self.lock();
        loop {
            if let Some((offset, len)) = g.request
                && !g.handed
                && g.reply.is_none()
            {
                g.handed = true;
                return Event::Read { offset, len };
            }
            if let Some(r) = g.done.take() {
                return Event::Done(r);
            }
            if g.closed {
                return Event::Done(errno::EIO);
            }
            g = self.wait_on(g);
        }
    }

    /// Guest side: the bytes of the request handed out (an error ends the
    /// read with that error).
    pub fn supply(&self, data: Result<Vec<u8>, i32>) {
        let mut g = self.lock();
        if g.request.is_some() && g.handed && g.reply.is_none() {
            g.reply = Some(data);
            self.cv.notify_all();
        }
    }

    /// Fails every read from now on.
    pub fn close(&self) {
        let mut g = self.lock();
        g.closed = true;
        self.cv.notify_all();
    }
}

/// Reads ahead in blocks of this size.
const BLOCK: u32 = 64 * 1024;

struct Cache {
    at: u64,
    data: Vec<u8>,
}

/// A guest source of known length on a [`Pump`], with one read-ahead block.
pub struct Source {
    pump: Arc<Pump>,
    len: u64,
    cache: Mutex<Cache>,
}

impl Source {
    pub fn new(pump: Arc<Pump>, len: u64) -> Arc<Source> {
        Arc::new(Source {
            pump,
            len,
            cache: Mutex::new(Cache {
                at: 0,
                data: Vec::new(),
            }),
        })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Reads into `buf` at `offset`; returns the bytes read (0 at the end).
    pub fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, i32> {
        if offset >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let want = (buf.len() as u64).min(self.len - offset) as usize;
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let mut done = 0usize;
        while done < want {
            let pos = offset + done as u64;
            if pos >= c.at && pos < c.at + c.data.len() as u64 {
                let from = (pos - c.at) as usize;
                let n = (c.data.len() - from).min(want - done);
                buf[done..done + n].copy_from_slice(&c.data[from..from + n]);
                done += n;
                continue;
            }
            let ask = ((want - done) as u64)
                .max(u64::from(BLOCK))
                .min(self.len - pos)
                .min(u64::from(u32::MAX)) as u32;
            let data = self.pump.read_at(pos, ask)?;
            if data.is_empty() {
                break; // shorter than announced
            }
            c.at = pos;
            c.data = data;
        }
        Ok(done)
    }
}

/// `Read + Seek` over a [`Source`].
pub struct Reader {
    src: Arc<Source>,
    pos: u64,
}

impl Reader {
    pub fn new(src: Arc<Source>) -> Reader {
        Reader { src, pos: 0 }
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self
            .src
            .read_at(self.pos, buf)
            .map_err(|e| io::Error::from_raw_os_error(-e))?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let p = match to {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(d) => self.src.len() as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if p < 0 {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Serves a pump from `data` on a thread of its own, as a guest would,
    /// until the operation on the other side finishes.
    pub fn serve(pump: &Arc<Pump>, data: &[u8]) -> i32 {
        loop {
            match pump.wait() {
                Event::Done(r) => return r,
                Event::Read { offset, len } => {
                    let o = (offset as usize).min(data.len());
                    let e = (o + len as usize).min(data.len());
                    pump.supply(Ok(data[o..e].to_vec()));
                }
            }
        }
    }

    #[test]
    fn reads_go_through_the_guest() {
        let pump = Pump::new();
        let data: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
        let src = Source::new(pump.clone(), data.len() as u64);
        let p2 = pump.clone();
        let t = std::thread::spawn(move || {
            let mut r = Reader::new(src);
            let mut b = vec![0u8; 100];
            r.seek(SeekFrom::Start(70_000)).unwrap();
            r.read_exact(&mut b).unwrap();
            assert_eq!(b[0], (70_000u32) as u8);
            r.seek(SeekFrom::End(-10)).unwrap();
            let n = r.read(&mut b).unwrap();
            assert_eq!(n, 10);
            p2.finish(7);
        });
        assert_eq!(serve(&pump, &data), 7);
        t.join().unwrap();
    }
}
