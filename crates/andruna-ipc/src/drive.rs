//! The background driver's control channel (ADR 0163): a development and
//! test pipe beside sysd's own, through which a tool on the same desktop
//! lists the task windows, takes their pictures as composed and gives
//! their apps input, without Windows' input stack.
//!
//! sysd creates the pipe only when the driver is enabled (`--drive` or
//! `ANDRUNA_DRIVE=1`); a shipped sysd started normally has none. The pipe
//! is the user's alone and refuses every AppContainer
//! ([`PipeSecurity::current_user_no_app_containers`]); sysd also checks
//! each client's process ([`peer_allowed`]). App processes therefore
//! cannot reach it, and with it no app can drive another one.
//!
//! The format: frames of a `u32` little-endian length and that many bytes,
//! at most [`MAX_FRAME`]. A request is the command and its arguments,
//! UTF-8, separated by NUL bytes (so text with spaces or any script needs
//! no quoting). A reply is a status byte (0 ok, 1 error), a `u32` length,
//! that much UTF-8 text, then binary data to the end (a screenshot).

use std::fs::File;
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use crate::pipe::{Endpoint, Error, PipeListener, PipeSecurity};
use crate::sys;

/// The largest frame: a screenshot of a large window with room to spare.
pub const MAX_FRAME: usize = 256 << 20;

/// The environment variable that enables the driver in sysd when `1`.
pub const ENV: &str = "ANDRUNA_DRIVE";

/// `\\.\pipe\Andruna.drive.<user SID>.<session>.<instance>`
pub fn pipe_name(endpoint: &Endpoint) -> String {
    endpoint
        .pipe_name()
        .replacen(r"\\.\pipe\Andruna.sysd.", r"\\.\pipe\Andruna.drive.", 1)
}

/// The pipe's server end, created with the driver's security.
pub fn bind(endpoint: &Endpoint) -> io::Result<PipeListener> {
    PipeListener::bind_name(
        &pipe_name(endpoint),
        &PipeSecurity::current_user_no_app_containers(endpoint),
    )
}

/// Whether the process `pid` may use the driver: it runs as `endpoint`'s
/// user and not in an AppContainer. The pipe's DACL already keeps others
/// out; this is the second check, on the server's side.
pub fn peer_allowed(endpoint: &Endpoint, pid: u32) -> bool {
    pid != 0
        && sys::process_user_sid(pid).is_ok_and(|s| &s == endpoint.user())
        && sys::process_is_app_container(pid).is_ok_and(|ac| !ac)
}

/// The owner and DACL of the driver's pipe as SDDL, read from an open
/// client handle (tests).
pub fn pipe_sddl(endpoint: &Endpoint) -> io::Result<String> {
    let h = sys::open_pipe_client(&sys::wide(&pipe_name(endpoint)))?;
    sys::object_sddl(&h)
}

pub fn write_frame(w: &mut impl Write, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "frame too large",
        ));
    }
    let mut buf = Vec::with_capacity(4 + payload.len());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(payload);
    w.write_all(&buf)?;
    w.flush()
}

/// Reads one frame; `Ok(None)` at the end of the stream.
pub fn read_frame(r: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e)
            if e.kind() == io::ErrorKind::UnexpectedEof
                || e.raw_os_error() == Some(109) /* ERROR_BROKEN_PIPE */ =>
        {
            return Ok(None);
        }
        Err(e) => return Err(e),
    }
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut buf = vec![0u8; n];
    r.read_exact(&mut buf)?;
    Ok(Some(buf))
}

pub fn encode_request<S: AsRef<str>>(args: &[S]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push(0);
        }
        out.extend_from_slice(a.as_ref().as_bytes());
    }
    out
}

pub fn decode_request(b: &[u8]) -> io::Result<Vec<String>> {
    let s = std::str::from_utf8(b)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "request is not UTF-8"))?;
    if s.is_empty() {
        return Ok(Vec::new());
    }
    Ok(s.split('\0').map(str::to_string).collect())
}

/// A reply: success, a text and binary data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub ok: bool,
    pub text: String,
    pub data: Vec<u8>,
}

impl Reply {
    pub fn ok(text: impl Into<String>) -> Reply {
        Reply {
            ok: true,
            text: text.into(),
            data: Vec::new(),
        }
    }

    pub fn error(text: impl Into<String>) -> Reply {
        Reply {
            ok: false,
            text: text.into(),
            data: Vec::new(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(5 + self.text.len() + self.data.len());
        out.push(u8::from(!self.ok));
        out.extend_from_slice(&(self.text.len() as u32).to_le_bytes());
        out.extend_from_slice(self.text.as_bytes());
        out.extend_from_slice(&self.data);
        out
    }

    pub fn decode(b: &[u8]) -> io::Result<Reply> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "bad reply");
        if b.len() < 5 {
            return Err(bad());
        }
        let n = u32::from_le_bytes([b[1], b[2], b[3], b[4]]) as usize;
        let text = b.get(5..5 + n).ok_or_else(bad)?;
        Ok(Reply {
            ok: b[0] == 0,
            text: String::from_utf8(text.to_vec()).map_err(|_| bad())?,
            data: b[5 + n..].to_vec(),
        })
    }
}

/// A screenshot in a reply's data: width, height (`u32` LE each), then
/// BGRA rows, top first.
pub fn encode_image(width: u32, height: u32, bgra: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + bgra.len());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(bgra);
    out
}

/// (width, height, BGRA) of [`encode_image`]'s data.
pub fn decode_image(data: &[u8]) -> io::Result<(u32, u32, &[u8])> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "bad image");
    if data.len() < 8 {
        return Err(bad());
    }
    let w = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let h = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let px = &data[8..];
    if px.len() != (w as usize) * (h as usize) * 4 {
        return Err(bad());
    }
    Ok((w, h, px))
}

/// The server's side of one client connection.
pub struct ServerConnection(crate::pipe::Connection);

impl ServerConnection {
    pub fn new(c: crate::pipe::Connection) -> Self {
        Self(c)
    }

    pub fn peer_pid(&self) -> u32 {
        self.0.peer_pid()
    }

    /// The next request; `Ok(None)` when the client closed the pipe.
    pub fn read_request(&mut self) -> io::Result<Option<Vec<String>>> {
        match read_frame(self.0.file())? {
            Some(b) => decode_request(&b).map(Some),
            None => Ok(None),
        }
    }

    pub fn write_reply(&mut self, r: &Reply) -> io::Result<()> {
        write_frame(self.0.file(), &r.encode())
    }
}

const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_PIPE_BUSY: i32 = 231;

/// A connection to a sysd's driver.
pub struct Client {
    file: File,
}

impl Client {
    /// Connects to the driver of the endpoint's sysd, waiting up to `wait`
    /// for the pipe. [`Error::NotRunning`] when sysd runs without the
    /// driver (or does not run). The server must run as this user.
    pub fn connect(endpoint: &Endpoint, wait: Duration) -> Result<Client, Error> {
        let name = sys::wide(&pipe_name(endpoint));
        let deadline = Instant::now() + wait;
        let handle = loop {
            match sys::open_pipe_client(&name) {
                Ok(h) => break h,
                Err(e) => {
                    let now = Instant::now();
                    let code = e.raw_os_error();
                    if now >= deadline {
                        return Err(match code {
                            Some(ERROR_FILE_NOT_FOUND) | Some(ERROR_PIPE_BUSY) => Error::NotRunning,
                            _ => Error::Io(e),
                        });
                    }
                    match code {
                        Some(ERROR_PIPE_BUSY) => {
                            let ms = (deadline - now).as_millis().clamp(1, 1000) as u32;
                            sys::wait_named_pipe(&name, ms);
                        }
                        Some(ERROR_FILE_NOT_FOUND) => std::thread::sleep(Duration::from_millis(20)),
                        _ => return Err(Error::Io(e)),
                    }
                }
            }
        };
        let server_pid = sys::pipe_server_pid(&handle)?;
        match sys::process_user_sid(server_pid) {
            Ok(sid) if &sid == endpoint.user() => {}
            _ => return Err(Error::WrongServerUser { pid: server_pid }),
        }
        Ok(Client {
            file: File::from(handle),
        })
    }

    /// Sends a command and waits for its reply.
    pub fn call<S: AsRef<str>>(&mut self, args: &[S]) -> Result<Reply, Error> {
        write_frame(&mut self.file, &encode_request(args))?;
        let b = read_frame(&mut self.file)?.ok_or(Error::Closed)?;
        Reply::decode(&b).map_err(Error::Io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let e = Endpoint::for_current_user("unit").unwrap();
        let n = pipe_name(&e);
        assert!(n.starts_with(r"\\.\pipe\Andruna.drive.S-1-5-"), "{n}");
        assert!(n.ends_with(".unit"));
    }

    #[test]
    fn requests_and_replies() {
        let args = ["text", "org.example", "שלום עולם"];
        let b = encode_request(&args);
        assert_eq!(decode_request(&b).unwrap(), args);
        assert!(decode_request(&[]).unwrap().is_empty());
        let r = Reply {
            ok: true,
            text: "done".into(),
            data: encode_image(2, 1, &[1, 2, 3, 4, 5, 6, 7, 8]),
        };
        let back = Reply::decode(&r.encode()).unwrap();
        assert_eq!(back, r);
        let (w, h, px) = decode_image(&back.data).unwrap();
        assert_eq!((w, h, px.len()), (2, 1, 8));
        assert!(!Reply::decode(&Reply::error("no").encode()).unwrap().ok);
        let mut buf = Vec::new();
        write_frame(&mut buf, b"abc").unwrap();
        let mut r = &buf[..];
        assert_eq!(read_frame(&mut r).unwrap().unwrap(), b"abc");
        assert!(read_frame(&mut r).unwrap().is_none());
    }

    #[test]
    fn this_process_is_an_allowed_peer() {
        let e = Endpoint::for_current_user("unit").unwrap();
        assert!(peer_allowed(&e, std::process::id()));
        assert!(!peer_allowed(&e, 0));
    }
}
