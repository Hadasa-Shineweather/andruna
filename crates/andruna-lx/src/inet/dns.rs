//! The resolver: netd's DNS proxy protocol at `/dev/socket/dnsproxyd`,
//! answered from Windows' resolver (`GetAddrInfoW`, `GetNameInfoW`).
//! ADR 0065.
//!
//! bionic sends `getaddrinfo`, `gethostbyname` and `gethostbyaddr` to the
//! proxy when its netd client library gives it the proxy's descriptor
//! (`dnsOpenProxy`): one command of space-separated words ending in a NUL
//! byte, then it reads the answer until the connection closes:
//!
//! - `getaddrinfo <host> <service> <flags> <family> <socktype> <protocol>
//!   [<netid>]` (`^` for a missing host or service, `-1` for no hint):
//!   `222\0`, then per address the big-endian 32-bit values 1, flags,
//!   family, socket type, protocol, the `sockaddr` length and bytes, the
//!   canonical name's length (with its NUL, 0 for none) and bytes, and a
//!   final 0.
//! - `gethostbyname <netid> <name> <family>` and
//!   `gethostbyaddr <address> <length> <family> <netid>`: `222\0` and a
//!   serialized `hostent` (name, aliases, address type, address length,
//!   addresses; strings and lists as big-endian lengths and bytes, each
//!   list ended by a 0 length).
//!
//! A failure is `401\0`, a big-endian length 4 and the `EAI_*` (or
//! `h_errno`) value; bionic reports `EAI_NODATA` / `HOST_NOT_FOUND`
//! whatever the value.
//!
//! A process without network access (an app without `INTERNET`, whose
//! AppContainer has no `internetClient` capability) cannot connect to the
//! proxy: the connection fails with `EACCES`, as netd's socket refuses an
//! app outside the `inet` group. bionic then falls back to its own
//! resolver, which finds names in `/system/etc/hosts` (`localhost`) and
//! fails for the rest (no name server is configured, and it could not
//! open an internet socket anyway): the app sees `EAI_NODATA` (Java's `UnknownHostException`), as on Android
//! (ADR 0100).

use std::net::{IpAddr, SocketAddr};

use super::{from_win, linux_sockaddr};
use crate::errno::SysResult;
use crate::fd::OpenFile;
use crate::linux::fcntl::O_RDWR;
use crate::socket::{MSG_NOSIGNAL, SendAnc, Socket};
use crate::sys::net as os;

/// Where bionic's netd client connects.
pub const PROXY_PATH: &str = "/dev/socket/dnsproxyd";

/// Serves the proxy at [`PROXY_PATH`] in this process. The host calls it
/// once at start-up. As netd's socket (owned by the `inet` group), it
/// refuses a process without network access with `EACCES`
/// ([`super::check_access`], ADR 0100).
pub fn register() -> SysResult<()> {
    crate::socket::register_restricted_service(PROXY_PATH, serve, super::check_access)
}

const QUERY_RESULT: &[u8; 4] = b"222\0";
const OPERATION_FAILED: &[u8; 4] = b"401\0";
const COMMAND_NOT_RECOGNIZED: &[u8; 4] = b"500\0";

// bionic's netdb.h.
const AI_MASK: i32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x100 | 0x400 | 0x800;
const EAI_AGAIN: i32 = 2;
const EAI_BADFLAGS: i32 = 3;
const EAI_FAIL: i32 = 4;
const EAI_FAMILY: i32 = 5;
const EAI_MEMORY: i32 = 6;
const EAI_NODATA: i32 = 7;
const EAI_NONAME: i32 = 8;
const EAI_SERVICE: i32 = 9;
const EAI_SOCKTYPE: i32 = 10;
const HOST_NOT_FOUND: i32 = 1;

const AF_UNSPEC: i32 = 0;
const AF_INET: i32 = 2;
const AF_INET6: i32 = 10;
const WIN_AF_INET6: i32 = 23;

/// One connection: reads the command, writes the answer, closes.
fn serve(conn: Socket) {
    let file = OpenFile::new(Box::new(conn), O_RDWR);
    let Some(s) = file.downcast::<Socket>() else {
        return;
    };
    let mut cmd = Vec::new();
    while !cmd.contains(&0) && cmd.len() < 4096 {
        match s.recv(&file, 4096, 0) {
            Ok(r) if !r.data.is_empty() => cmd.extend_from_slice(&r.data),
            _ => return,
        }
    }
    let end = cmd.iter().position(|&b| b == 0).unwrap_or(cmd.len());
    let reply = answer(&cmd[..end]);
    let _ = s.send(&file, &reply, SendAnc::default(), None, MSG_NOSIGNAL);
}

fn be(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn failed(code: i32) -> Vec<u8> {
    let mut v = OPERATION_FAILED.to_vec();
    be(&mut v, 4);
    v.extend_from_slice(&code.to_ne_bytes());
    v
}

/// The `EAI_*` value of a `GetAddrInfoW` failure.
fn eai_of(e: i32) -> i32 {
    match e {
        // WSAHOST_NOT_FOUND
        11001 => EAI_NONAME,
        // WSATRY_AGAIN
        11002 => EAI_AGAIN,
        // WSANO_RECOVERY
        11003 => EAI_FAIL,
        // WSANO_DATA
        11004 => EAI_NODATA,
        // WSAEAFNOSUPPORT
        10047 => EAI_FAMILY,
        // WSAESOCKTNOSUPPORT
        10044 => EAI_SOCKTYPE,
        // WSATYPE_NOT_FOUND
        10109 => EAI_SERVICE,
        // WSAEINVAL
        10022 => EAI_BADFLAGS,
        // WSA_NOT_ENOUGH_MEMORY
        8 => EAI_MEMORY,
        _ => EAI_FAIL,
    }
}

fn win_family(linux: i32) -> Option<i32> {
    match linux {
        -1 | AF_UNSPEC => Some(0),
        AF_INET => Some(2),
        AF_INET6 => Some(WIN_AF_INET6),
        _ => None,
    }
}

fn arg<'a>(words: &[&'a str], i: usize) -> Option<&'a str> {
    words.get(i).copied().filter(|w| *w != "^")
}

fn num(words: &[&str], i: usize) -> Option<i32> {
    words.get(i)?.parse().ok()
}

/// The answer to one proxy command (without its NUL).
pub fn answer(cmd: &[u8]) -> Vec<u8> {
    let Ok(text) = core::str::from_utf8(cmd) else {
        return COMMAND_NOT_RECOGNIZED.to_vec();
    };
    let words: Vec<&str> = text.split(' ').collect();
    match words.first().copied() {
        Some("getaddrinfo") => getaddrinfo(&words).unwrap_or_else(|| failed(EAI_FAIL)),
        Some("gethostbyname") => gethostbyname(&words).unwrap_or_else(|| failed(HOST_NOT_FOUND)),
        Some("gethostbyaddr") => gethostbyaddr(&words).unwrap_or_else(|| failed(HOST_NOT_FOUND)),
        _ => COMMAND_NOT_RECOGNIZED.to_vec(),
    }
}

fn getaddrinfo(w: &[&str]) -> Option<Vec<u8>> {
    let (host, service) = (arg(w, 1), arg(w, 2));
    let (flags, family, socktype, protocol) = (num(w, 3)?, num(w, 4)?, num(w, 5)?, num(w, 6)?);
    let flags = if flags == -1 { 0 } else { flags };
    if flags & !AI_MASK != 0 {
        return Some(failed(EAI_BADFLAGS));
    }
    let Some(wfam) = win_family(family) else {
        return Some(failed(EAI_FAMILY));
    };
    let hints = (flags, wfam, socktype.max(0), protocol.max(0));
    let list = match os::getaddrinfo(host, service, hints) {
        Ok(l) => l,
        Err(e) => return Some(failed(eai_of(e))),
    };
    let mut out = QUERY_RESULT.to_vec();
    let mut canon_sent = false;
    for ai in list {
        let Some(addr) = from_win(&ai.addr) else {
            continue;
        };
        let sa = linux_sockaddr(&addr);
        be(&mut out, 1);
        be(&mut out, flags);
        be(&mut out, if addr.is_ipv4() { AF_INET } else { AF_INET6 });
        be(&mut out, ai.socktype);
        be(&mut out, ai.protocol);
        be(&mut out, sa.len() as i32);
        out.extend_from_slice(&sa);
        // The canonical name comes with the first address, as Linux.
        match ai.canonname.filter(|_| !canon_sent) {
            Some(c) => {
                canon_sent = true;
                be(&mut out, c.len() as i32 + 1);
                out.extend_from_slice(c.as_bytes());
                out.push(0);
            }
            None => be(&mut out, 0),
        }
    }
    be(&mut out, 0);
    Some(out)
}

/// A serialized `hostent`.
fn hostent(name: &str, family: i32, addrs: &[IpAddr]) -> Vec<u8> {
    let mut out = QUERY_RESULT.to_vec();
    be(&mut out, name.len() as i32 + 1);
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    // No aliases.
    be(&mut out, 0);
    be(&mut out, family);
    be(&mut out, if family == AF_INET { 4 } else { 16 });
    for a in addrs {
        let b = match a {
            IpAddr::V4(v) => v.octets().to_vec(),
            IpAddr::V6(v) => v.octets().to_vec(),
        };
        be(&mut out, b.len() as i32);
        out.extend_from_slice(&b);
    }
    be(&mut out, 0);
    out
}

fn gethostbyname(w: &[&str]) -> Option<Vec<u8>> {
    let name = arg(w, 2)?;
    let family = num(w, 3)?;
    if family != AF_INET && family != AF_INET6 {
        return None;
    }
    // AI_CANONNAME; one socket type so that each address comes once.
    let hints = (0x2, win_family(family)?, 1, 0);
    let list = os::getaddrinfo(Some(name), None, hints).ok()?;
    let canon = list.iter().find_map(|a| a.canonname.clone());
    let mut addrs: Vec<IpAddr> = Vec::new();
    for ai in &list {
        if let Some(a) = from_win(&ai.addr).map(|a| a.ip())
            && !addrs.contains(&a)
        {
            addrs.push(a);
        }
    }
    if addrs.is_empty() {
        return None;
    }
    Some(hostent(canon.as_deref().unwrap_or(name), family, &addrs))
}

fn gethostbyaddr(w: &[&str]) -> Option<Vec<u8>> {
    let ip: IpAddr = arg(w, 1)?.parse().ok()?;
    let family = num(w, 3)?;
    let ok = matches!(
        (ip, family),
        (IpAddr::V4(_), AF_INET) | (IpAddr::V6(_), AF_INET6)
    );
    if !ok {
        return None;
    }
    let sa = super::win_sockaddr(&SocketAddr::new(ip, 0));
    let name = os::host_name_of(&sa).ok()?;
    Some(hostent(&name, family, &[ip]))
}
