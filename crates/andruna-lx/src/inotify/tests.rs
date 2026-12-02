//! inotify tests: real directory changes made through lx's file calls.

use super::*;
use crate::fs;
use crate::linux::fcntl::{AT_FDCWD, O_CREAT, O_WRONLY};

struct Ev {
    wd: i32,
    mask: u32,
    cookie: u32,
    name: String,
}

fn parse(b: &[u8]) -> Vec<Ev> {
    let mut v = Vec::new();
    let mut at = 0;
    while at + EVENT_HEADER <= b.len() {
        let int = |o: usize| u32::from_ne_bytes(b[at + o..at + o + 4].try_into().unwrap());
        let len = int(12) as usize;
        let raw = &b[at + 16..at + 16 + len];
        let n = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
        v.push(Ev {
            wd: int(0) as i32,
            mask: int(4),
            cookie: int(8),
            name: String::from_utf8_lossy(&raw[..n]).into_owned(),
        });
        at += 16 + len;
    }
    v
}

/// Reads events until `want` events arrived or 5 s passed.
fn read_events(fd: i32, want: usize) -> Vec<Ev> {
    let mut all = Vec::new();
    let t = std::time::Instant::now();
    while all.len() < want && t.elapsed().as_secs() < 5 {
        let mut b = vec![0u8; 4096];
        match fs::read(fd, UserBuf::from_mut(&mut b)) {
            Ok(n) => all.extend(parse(&b[..n])),
            Err(Errno::EAGAIN) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(e) => panic!("read: {e:?}"),
        }
    }
    all
}

fn touch(p: &str) {
    let fd = fs::openat(AT_FDCWD, p.as_bytes(), O_CREAT | O_WRONLY, 0o644).unwrap();
    fs::close(fd).unwrap();
}

#[test]
fn directory_events() {
    let d = crate::fs::tests::test_dir("inotify-dir");
    let fd = inotify_init1(IN_NONBLOCK | IN_CLOEXEC).unwrap();
    let mut b = [0u8; 64];
    assert_eq!(fs::read(fd, UserBuf::from_mut(&mut b)), Err(Errno::EAGAIN));
    let wd = add_watch(
        fd,
        d.as_bytes(),
        IN_CREATE | IN_DELETE | IN_MODIFY | IN_MOVED_FROM | IN_MOVED_TO,
    )
    .unwrap();
    assert!(wd > 0);
    // The same directory again: the same descriptor.
    assert_eq!(add_watch(fd, d.as_bytes(), IN_CREATE | IN_MASK_ADD), Ok(wd));
    assert_eq!(
        add_watch(fd, d.as_bytes(), IN_CREATE | IN_MASK_CREATE),
        Err(Errno::EEXIST)
    );
    let f = format!("{d}/a.txt");
    touch(&f);
    let w = fs::openat(AT_FDCWD, f.as_bytes(), O_WRONLY, 0).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(fs::write(w, UserBuf::from_ref(b"data")), Ok(4));
    fs::close(w).unwrap();
    fs::mkdirat(AT_FDCWD, format!("{d}/sub").as_bytes(), 0o755).unwrap();
    fs::renameat2(
        AT_FDCWD,
        f.as_bytes(),
        AT_FDCWD,
        format!("{d}/b.txt").as_bytes(),
        0,
    )
    .unwrap();
    fs::unlinkat(AT_FDCWD, format!("{d}/b.txt").as_bytes(), 0).unwrap();
    let ev = read_events(fd, 6);
    let has = |mask: u32, name: &str| {
        ev.iter()
            .any(|e| e.wd == wd && e.mask == mask && e.name == name)
    };
    let dump: Vec<String> = ev
        .iter()
        .map(|e| format!("{} {:#x} {} {}", e.wd, e.mask, e.cookie, e.name))
        .collect();
    assert!(has(IN_CREATE, "a.txt"), "create {dump:?}");
    assert!(has(IN_MODIFY, "a.txt"), "modify");
    assert!(has(IN_CREATE | IN_ISDIR, "sub"), "mkdir");
    assert!(has(IN_DELETE, "b.txt"), "delete");
    let from = ev
        .iter()
        .find(|e| e.mask == IN_MOVED_FROM)
        .expect("moved from");
    let to = ev.iter().find(|e| e.mask == IN_MOVED_TO).expect("moved to");
    assert_eq!((from.name.as_str(), to.name.as_str()), ("a.txt", "b.txt"));
    assert!(from.cookie != 0 && from.cookie == to.cookie);
    // FIONREAD and poll.
    touch(&format!("{d}/c.txt"));
    let t = std::time::Instant::now();
    while FDS.get(fd).unwrap().ops().poll() & POLLIN == 0 {
        assert!(t.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let mut n = 0i32;
    crate::fd::ioctl(
        fd,
        crate::linux::ioctl::FIONREAD,
        &mut n as *mut i32 as usize,
    )
    .unwrap();
    assert_eq!(n, 32);
    // A buffer too small for the next event.
    let mut small = [0u8; 8];
    assert_eq!(
        fs::read(fd, UserBuf::from_mut(&mut small)),
        Err(Errno::EINVAL)
    );
    // rm_watch queues IN_IGNORED.
    rm_watch(fd, wd).unwrap();
    assert_eq!(rm_watch(fd, wd), Err(Errno::EINVAL));
    let ev = read_events(fd, 2);
    assert!(ev.iter().any(|e| e.wd == wd && e.mask == IN_IGNORED));
    fs::close(fd).unwrap();
}

#[test]
fn file_watch_and_errors() {
    let d = crate::fs::tests::test_dir("inotify-file");
    let f = format!("{d}/watched");
    touch(&f);
    touch(&format!("{d}/other"));
    let fd = inotify_init1(IN_NONBLOCK).unwrap();
    assert_eq!(
        add_watch(fd, f.as_bytes(), IN_MODIFY | IN_ONLYDIR),
        Err(Errno::ENOTDIR)
    );
    assert_eq!(add_watch(fd, f.as_bytes(), 0), Err(Errno::EINVAL));
    assert_eq!(
        add_watch(fd, format!("{d}/missing").as_bytes(), IN_MODIFY),
        Err(Errno::ENOENT)
    );
    let wd = add_watch(fd, f.as_bytes(), IN_MODIFY | IN_ATTRIB | IN_DELETE_SELF).unwrap();
    // A change to another file of the directory is not reported.
    let o = fs::openat(AT_FDCWD, format!("{d}/other").as_bytes(), O_WRONLY, 0).unwrap();
    fs::write(o, UserBuf::from_ref(b"x")).unwrap();
    fs::close(o).unwrap();
    let w = fs::openat(AT_FDCWD, f.as_bytes(), O_WRONLY, 0).unwrap();
    fs::write(w, UserBuf::from_ref(b"y")).unwrap();
    fs::close(w).unwrap();
    // Events arrive a few milliseconds after the change (a documented
    // deviation): the modification is read before the file is deleted, or
    // Windows' report of it may come after the deletion, when the file no
    // longer exists and the report is dropped.
    let mut ev = read_events(fd, 1);
    assert!(ev.iter().any(|e| e.mask & (IN_MODIFY | IN_ATTRIB) != 0));
    fs::unlinkat(AT_FDCWD, f.as_bytes(), 0).unwrap();
    ev.extend(read_events(fd, 2));
    assert!(ev.iter().all(|e| e.wd == wd && e.name.is_empty()));
    assert!(ev.iter().any(|e| e.mask == IN_DELETE_SELF));
    assert!(ev.iter().any(|e| e.mask == IN_IGNORED));
    assert_eq!(add_watch(9999, d.as_bytes(), IN_MODIFY), Err(Errno::EBADF));
    let [r, w] = crate::pipe::pipe2(0).unwrap();
    assert_eq!(add_watch(r, d.as_bytes(), IN_MODIFY), Err(Errno::EINVAL));
    fs::close(r).unwrap();
    fs::close(w).unwrap();
    assert_eq!(inotify_init1(0x1), Err(Errno::EINVAL));
    fs::close(fd).unwrap();
}

#[test]
fn blocking_read_wakes_and_oneshot() {
    let d = crate::fs::tests::test_dir("inotify-block");
    let fd = inotify_init1(0).unwrap();
    let wd = add_watch(fd, d.as_bytes(), IN_CREATE | IN_ONESHOT).unwrap();
    let dd = d.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        touch(&format!("{dd}/x"));
        touch(&format!("{dd}/y"));
    });
    let mut b = vec![0u8; 4096];
    let n = fs::read(fd, UserBuf::from_mut(&mut b)).unwrap();
    t.join().unwrap();
    let mut ev = parse(&b[..n]);
    ev.extend(read_events_after(fd));
    assert_eq!(ev[0].mask, IN_CREATE);
    assert_eq!(ev[0].name, "x");
    // One shot: then IN_IGNORED and nothing for y.
    assert!(ev.iter().any(|e| e.wd == wd && e.mask == IN_IGNORED));
    assert!(!ev.iter().any(|e| e.name == "y"));
    fs::close(fd).unwrap();
}

/// What else is queued within 200 ms (for blocking descriptors).
fn read_events_after(fd: i32) -> Vec<Ev> {
    std::thread::sleep(std::time::Duration::from_millis(200));
    let f = FDS.get(fd).unwrap();
    let mut v = Vec::new();
    while f.ops().poll() & POLLIN != 0 {
        let mut b = vec![0u8; 4096];
        let n = fs::read(fd, UserBuf::from_mut(&mut b)).unwrap();
        v.extend(parse(&b[..n]));
    }
    v
}

#[test]
fn event_layout() {
    let e = Event {
        wd: 3,
        mask: IN_CREATE,
        cookie: 0,
        name: b"abc".to_vec(),
    };
    let mut out = Vec::new();
    e.encode(&mut out);
    assert_eq!(out.len(), 32);
    assert_eq!(&out[12..16], &16u32.to_ne_bytes());
    assert_eq!(&out[16..20], b"abc\0");
    let e = Event {
        name: Vec::new(),
        ..e
    };
    assert_eq!(e.size(), 16);
}

/// One write, one `IN_MODIFY`: the repeat Windows sends when the file is
/// closed (the directory's copy of its metadata) is not an event.
#[test]
fn one_write_is_one_modification() {
    let d = crate::fs::tests::test_dir("inotify-once");
    let f = format!("{d}/once");
    touch(&f);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let fd = inotify_init1(IN_NONBLOCK).unwrap();
    add_watch(fd, d.as_bytes(), IN_MODIFY | IN_ATTRIB).unwrap();
    let w = fs::openat(AT_FDCWD, f.as_bytes(), O_WRONLY, 0).unwrap();
    fs::write(w, UserBuf::from_ref(b"data")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    fs::close(w).unwrap();
    let mut ev = read_events(fd, 1);
    std::thread::sleep(std::time::Duration::from_millis(200));
    ev.extend(read_events(fd, 0));
    let masks: Vec<u32> = ev.iter().map(|e| e.mask).collect();
    assert_eq!(
        masks.iter().filter(|m| **m == IN_MODIFY).count(),
        1,
        "{masks:x?}"
    );
    fs::close(fd).unwrap();
}

#[test]
fn delete_is_not_reported_as_a_modification() {
    let d = crate::fs::tests::test_dir("inotify-delete");
    let f = format!("{d}/gone");
    let w = fs::openat(AT_FDCWD, f.as_bytes(), O_CREAT | O_WRONLY, 0o644).unwrap();
    fs::write(w, UserBuf::from_ref(b"data")).unwrap();
    fs::close(w).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let fd = inotify_init1(IN_NONBLOCK).unwrap();
    let wd = add_watch(fd, d.as_bytes(), IN_MODIFY | IN_ATTRIB | IN_DELETE).unwrap();
    fs::unlinkat(AT_FDCWD, f.as_bytes(), 0).unwrap();
    let mut ev = read_events(fd, 1);
    std::thread::sleep(std::time::Duration::from_millis(100));
    ev.extend(read_events(fd, 0));
    let masks: Vec<u32> = ev.iter().map(|e| e.mask).collect();
    assert_eq!(masks, [IN_DELETE], "{masks:x?}");
    assert_eq!(ev[0].wd, wd);
    fs::close(fd).unwrap();
}
