//! Spike S6: the Binder broker (andruna-binder, as sysd hosts it) with
//! the C# Binder client prototype (`spikes/s6/cs/S6.Probe`) as one peer
//! and a guest-like Rust process (this program, through andruna-lx and
//! `/dev/binder` from andruna-binder-device, as a guest's bionic does) as
//! the other.
//!
//! ```text
//! s6-binder-peer cs-serves <S6.Probe.exe> [iters]  # C# is the context manager, Rust calls it
//! s6-binder-peer cs-calls  <S6.Probe.exe> [iters]  # Rust is the context manager, C# calls it
//! ```

use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use andruna_binder::host::Server;
use andruna_binder::transport::PIPE_ENV;
use andruna_binder::uapi::*;
use andruna_lx::fd::FDS;
use andruna_lx::linux::fcntl::*;
use andruna_lx::linux::mman::*;

const ROLE: &str = "S6_ROLE";
const MANAGER_UID: u32 = 1000;
const CLIENT_UID: u32 = 10_123;

fn ioctl(fd: i32, cmd: u32, arg: usize) {
    let f = FDS.get(fd).unwrap();
    f.ops().ioctl(&f, cmd, arg).map_err(|e| e.0).unwrap();
}

struct Dev(i32);

impl Dev {
    fn open() -> Self {
        andruna_binder_device::register();
        let fd = andruna_lx::fs::openat(AT_FDCWD, b"/dev/binder", O_RDWR | O_CLOEXEC, 0).unwrap();
        andruna_lx::mem::mmap(0, (1 << 20) - 8192, PROT_READ, MAP_PRIVATE | MAP_NORESERVE, fd, 0)
            .unwrap();
        Self(fd)
    }

    fn wr(&self, w: &[u8], read: bool) -> Vec<u8> {
        let mut rb = vec![0u8; 256];
        let mut bwr = binder_write_read {
            write_size: w.len() as u64,
            write_buffer: w.as_ptr() as u64,
            read_size: if read { 256 } else { 0 },
            read_buffer: rb.as_mut_ptr() as u64,
            ..Default::default()
        };
        ioctl(self.0, BINDER_WRITE_READ, &mut bwr as *mut _ as usize);
        rb.truncate(bwr.read_consumed as usize);
        rb
    }
}

fn cmd(out: &mut Vec<u8>, c: u32) {
    out.extend_from_slice(&c.to_ne_bytes());
}

fn tx(out: &mut Vec<u8>, c: u32, code: u32, flags: u32, data: &[u8]) {
    cmd(out, c);
    push(
        out,
        &binder_transaction_data {
            code,
            flags,
            data_size: data.len() as u64,
            buffer: data.as_ptr() as u64,
            ..Default::default()
        },
    );
}

fn parse(r: &[u8]) -> Vec<(u32, Option<binder_transaction_data>)> {
    let mut v = Vec::new();
    let mut pos = 0;
    while pos < r.len() {
        let c: u32 = read_at(r, pos).unwrap();
        let a = pos + 4;
        pos = a + ioc_size(c);
        v.push((
            c,
            matches!(c, BR_TRANSACTION | BR_REPLY).then(|| read_at(r, a).unwrap()),
        ));
    }
    v
}

fn data_of(tr: &binder_transaction_data) -> Vec<u8> {
    // SAFETY: the receive buffer, valid until freed.
    unsafe { std::slice::from_raw_parts(tr.buffer as *const u8, tr.data_size as usize) }.to_vec()
}

fn call(d: &Dev, code: u32, flags: u32, data: &[u8]) -> Vec<u8> {
    let mut w = Vec::new();
    tx(&mut w, BC_TRANSACTION, code, flags, data);
    if flags & TF_ONE_WAY != 0 {
        d.wr(&w, false);
        return Vec::new();
    }
    let mut first = true;
    loop {
        let r = d.wr(if first { &w } else { &[] }, true);
        first = false;
        for (c, tr) in parse(&r) {
            assert!(c != BR_DEAD_REPLY && c != BR_FAILED_REPLY, "call failed: {c:#x}");
            if c == BR_REPLY {
                let tr = tr.unwrap();
                let v = data_of(&tr);
                let mut f = Vec::new();
                cmd(&mut f, BC_FREE_BUFFER);
                f.extend_from_slice(&tr.buffer.to_ne_bytes());
                d.wr(&f, false);
                return v;
            }
        }
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn run_client(iters: usize) {
    let d = Dev::open();
    let r = call(&d, 3, 0, b"");
    println!(
        "IDENTITY pid={} uid={} self={}",
        i32::from_ne_bytes(r[..4].try_into().unwrap()),
        u32::from_ne_bytes(r[4..8].try_into().unwrap()),
        std::process::id()
    );
    for size in [100usize, 4096] {
        let payload = vec![0x5au8; size];
        for _ in 0..500 {
            call(&d, 1, 0, &payload);
        }
        let mut t = Vec::with_capacity(iters);
        for _ in 0..iters {
            let s = Instant::now();
            assert_eq!(call(&d, 1, 0, &payload).len(), size);
            t.push(s.elapsed().as_secs_f64() * 1e6);
        }
        println!(
            "ROUNDTRIP bytes={size} iters={iters} p50_us={:.1} p99_us={:.1}",
            pct(&mut t, 0.5),
            pct(&mut t, 0.99)
        );
    }
    call(&d, 99, TF_ONE_WAY, b"");
}

fn run_context_manager() {
    let d = Dev::open();
    let obj = flat_binder_object {
        flags: FLAT_BINDER_FLAG_ACCEPTS_FDS,
        ..Default::default()
    };
    ioctl(d.0, BINDER_SET_CONTEXT_MGR_EXT, &obj as *const _ as usize);
    let mut pending = Vec::new();
    cmd(&mut pending, BC_ENTER_LOOPER);
    let mut keep: Vec<Vec<u8>> = Vec::new();
    loop {
        let r = d.wr(&pending, true);
        pending = Vec::new();
        keep.clear();
        for (c, tr) in parse(&r) {
            let Some(tr) = tr else { continue };
            if c != BR_TRANSACTION {
                continue;
            }
            let reply = match tr.code {
                3 => {
                    let mut v = tr.sender_pid.to_ne_bytes().to_vec();
                    v.extend_from_slice(&tr.sender_euid.to_ne_bytes());
                    v
                }
                99 => std::process::exit(0),
                _ => data_of(&tr),
            };
            cmd(&mut pending, BC_FREE_BUFFER);
            pending.extend_from_slice(&tr.buffer.to_ne_bytes());
            if tr.flags & TF_ONE_WAY == 0 {
                tx(&mut pending, BC_REPLY, 0, 0, &reply);
            }
            // The reply data must outlive the ioctl that sends it.
            keep.push(reply);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let iters: usize = std::env::var("S6_ITERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5000);
    match std::env::var(ROLE).as_deref() {
        Ok("client") => return run_client(iters),
        Ok("sm") => return run_context_manager(),
        _ => {}
    }
    let (mode, cs) = match args.as_slice() {
        [_, m, cs, rest @ ..] => {
            if let Some(n) = rest.first() {
                // SAFETY: single-threaded at this point.
                unsafe { std::env::set_var("S6_ITERS", n) };
            }
            (m.clone(), cs.clone())
        }
        _ => {
            eprintln!("usage: s6-binder-peer cs-serves|cs-calls <S6.Probe.exe> [iters]");
            std::process::exit(2);
        }
    };
    let name = format!(r"\\.\pipe\andruna-s6-binder-{}", std::process::id());
    let uids: Arc<Mutex<Vec<(u32, u32)>>> = Arc::default();
    let u2 = uids.clone();
    let server = Server::start(
        &name,
        Box::new(move |pid| {
            for _ in 0..400 {
                if let Some(&(_, u)) = u2.lock().unwrap().iter().find(|(p, _)| *p == pid) {
                    return Some(u);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            None
        }),
    )
    .unwrap();
    let me = std::env::current_exe().unwrap();
    let rust = |role: &str| {
        Command::new(&me)
            .env(ROLE, role)
            .env(PIPE_ENV, &name)
            .stdout(Stdio::inherit())
            .spawn()
            .unwrap()
    };
    let csharp = |a: &[String]| {
        Command::new(&cs)
            .args(a)
            .env(PIPE_ENV, &name)
            .stdout(Stdio::inherit())
            .spawn()
            .unwrap()
    };
    let wait_cm = || {
        let t = Instant::now();
        while server.broker().stats().nodes == 0 {
            assert!(t.elapsed().as_secs() < 30, "no context manager");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        t.elapsed()
    };
    let (mut cm, mut client) = if mode == "cs-serves" {
        let start = Instant::now();
        let cm = csharp(&["binder-serve".into()]);
        uids.lock().unwrap().push((cm.id(), MANAGER_UID));
        wait_cm();
        println!(
            "CS_CONTEXT_MANAGER_READY ms={:.1}",
            start.elapsed().as_secs_f64() * 1e3
        );
        let c = rust("client");
        uids.lock().unwrap().push((c.id(), CLIENT_UID));
        (cm, c)
    } else {
        let cm = rust("sm");
        uids.lock().unwrap().push((cm.id(), MANAGER_UID));
        wait_cm();
        let c = csharp(&["binder-call".into(), iters.to_string()]);
        uids.lock().unwrap().push((c.id(), CLIENT_UID));
        (cm, c)
    };
    println!("CLIENT_PID {} UID {CLIENT_UID}", client.id());
    assert!(client.wait().unwrap().success(), "client failed");
    assert!(cm.wait().unwrap().success(), "context manager failed");
    let t = Instant::now();
    while server.broker().stats().procs != 0 {
        assert!(t.elapsed().as_secs() < 10, "processes not cleaned up");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    println!("CLEANUP ok");
}
