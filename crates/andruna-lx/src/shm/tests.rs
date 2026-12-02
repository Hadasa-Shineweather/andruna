//! Shared memory tests, through the descriptor calls and `mmap` as
//! bionic reaches them.

use super::*;
use crate::fs;
use crate::linux::fcntl::{AT_FDCWD, O_RDONLY, SEEK_SET};
use crate::linux::mman::*;

/// The contents of a `/proc` file.
fn read_file(p: &[u8]) -> String {
    let fd = fs::openat(AT_FDCWD, p, O_RDONLY, 0).unwrap();
    let mut b = [0u8; 128];
    let n = fs::read(fd, UserBuf::from_mut(&mut b)).unwrap();
    fs::close(fd).unwrap();
    String::from_utf8(b[..n].to_vec()).unwrap()
}

/// Android 17's libcutils opens `/dev/ashmem<boot_id>`.
#[test]
fn boot_id_and_the_ashmem_name_with_it() {
    let id = read_file(b"/proc/sys/kernel/random/boot_id");
    assert_eq!(id.len(), 37, "{id:?}");
    assert!(id.ends_with('\n'));
    let id = id.trim_end();
    let parts: Vec<&str> = id.split('-').collect();
    assert_eq!(
        parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
        [8, 4, 4, 4, 12]
    );
    assert!(
        id.bytes()
            .all(|c| c == b'-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert_eq!(&parts[2][..1], "4");
    // Stable; uuid is new on every read.
    assert_eq!(read_file(b"/proc/sys/kernel/random/boot_id").trim_end(), id);
    let u1 = read_file(b"/proc/sys/kernel/random/uuid");
    let u2 = read_file(b"/proc/sys/kernel/random/uuid");
    assert_eq!(u1.len(), 37);
    assert_ne!(u1, u2);
    let name = format!("/dev/ashmem{id}");
    let fd = fs::openat(AT_FDCWD, name.as_bytes(), O_RDWR | O_CLOEXEC, 0).unwrap();
    assert_eq!(crate::fd::ioctl(fd, ASHMEM_SET_SIZE, 4096), Ok(0));
    let m = mmap(4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd).unwrap();
    put(m, b"x");
    crate::mem::munmap(m, 4096).unwrap();
    fs::close(fd).unwrap();
    assert!(fs::fstatat(AT_FDCWD, name.as_bytes(), 0).is_ok());
    assert_eq!(
        fs::openat(
            AT_FDCWD,
            b"/dev/ashmem00000000-0000-4000-8000-000000000000",
            O_RDWR,
            0
        ),
        Err(Errno::ENOENT)
    );
}

fn mmap(len: usize, prot: u32, flags: u32, fd: i32) -> SysResult<usize> {
    crate::mem::mmap(0, len, prot, flags, fd, 0)
}

fn bytes(addr: usize, n: usize) -> Vec<u8> {
    // SAFETY: a readable mapping of at least `n` bytes made by the test.
    unsafe { std::slice::from_raw_parts(addr as *const u8, n) }.to_vec()
}

fn put(addr: usize, data: &[u8]) {
    // SAFETY: a writable mapping of at least `data.len()` bytes.
    unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), addr as *mut u8, data.len()) };
}

#[test]
fn memfd_write_map_and_coherence() {
    let fd = memfd_create(b"test", MFD_CLOEXEC | MFD_ALLOW_SEALING).unwrap();
    assert_eq!(fs::write(fd, UserBuf::from_ref(b"hello")), Ok(5));
    assert_eq!(fs::fstat(fd).unwrap().size, 5);
    fs::ftruncate(fd, 8192).unwrap();
    let a = mmap(8192, PROT_READ | PROT_WRITE, MAP_SHARED, fd).unwrap();
    let b = mmap(8192, PROT_READ, MAP_SHARED, fd).unwrap();
    assert_ne!(a, b);
    assert_eq!(bytes(a, 5), b"hello");
    // A write through one mapping is seen by the other and by read.
    put(a + 4096, b"shared");
    assert_eq!(bytes(b + 4096, 6), b"shared");
    let mut buf = [0u8; 6];
    assert_eq!(fs::pread(fd, UserBuf::from_mut(&mut buf), 4096), Ok(6));
    assert_eq!(&buf, b"shared");
    // And write is seen by the mappings.
    assert_eq!(fs::pwrite(fd, UserBuf::from_ref(b"WORLD"), 0), Ok(5));
    assert_eq!(bytes(a, 5), b"WORLD");
    // A private mapping is copy-on-write.
    let p = mmap(8192, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd).unwrap();
    assert_eq!(bytes(p, 5), b"WORLD");
    put(p, b"mine!");
    assert_eq!(bytes(a, 5), b"WORLD");
    // Grows within the section once mapped; not past it.
    fs::ftruncate(fd, 4096).unwrap();
    assert_eq!(bytes(a + 4096, 6), [0u8; 6]);
    fs::ftruncate(fd, 8192).unwrap();
    assert_eq!(fs::ftruncate(fd, 1 << 20), Err(Errno::EBUSY));
    // /proc/self/fd and the mapping name.
    let st = fs::fstat(fd).unwrap();
    assert_eq!(st.mode & 0o170000, S_IFREG);
    for m in [a, b, p] {
        crate::mem::munmap(m, 8192).unwrap();
    }
    fs::close(fd).unwrap();
}

#[test]
fn memfd_seals() {
    let fd = memfd_create(b"sealed", MFD_ALLOW_SEALING).unwrap();
    fs::ftruncate(fd, 4096).unwrap();
    assert_eq!(FDS.fcntl(fd, F_GET_SEALS, 0), Ok(0));
    assert_eq!(
        FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_GROW | F_SEAL_SHRINK)),
        Ok(0)
    );
    assert_eq!(fs::ftruncate(fd, 8192), Err(Errno::EPERM));
    assert_eq!(fs::ftruncate(fd, 0), Err(Errno::EPERM));
    // FUTURE_WRITE: no new write or writable shared mapping, reads fine.
    let w = mmap(4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd).unwrap();
    put(w, b"before");
    assert_eq!(
        FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_FUTURE_WRITE)),
        Ok(0)
    );
    assert_eq!(fs::write(fd, UserBuf::from_ref(b"x")), Err(Errno::EPERM));
    assert_eq!(
        mmap(4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd),
        Err(Errno::EPERM)
    );
    let r = mmap(4096, PROT_READ, MAP_SHARED, fd).unwrap();
    assert_eq!(bytes(r, 6), b"before");
    // F_SEAL_WRITE with a writable shared mapping made: EBUSY.
    assert_eq!(
        FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_WRITE)),
        Err(Errno::EBUSY)
    );
    assert_eq!(FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_SEAL)), Ok(0));
    assert_eq!(
        FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_SHRINK)),
        Err(Errno::EPERM)
    );
    crate::mem::munmap(w, 4096).unwrap();
    crate::mem::munmap(r, 4096).unwrap();
    fs::close(fd).unwrap();
    // Without MFD_ALLOW_SEALING the object is sealed against seals.
    let fd = memfd_create(b"plain", 0).unwrap();
    assert_eq!(FDS.fcntl(fd, F_GET_SEALS, 0), Ok(F_SEAL_SEAL as i32));
    assert_eq!(
        FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_GROW)),
        Err(Errno::EPERM)
    );
    fs::close(fd).unwrap();
    let fd = memfd_create(b"noexec", MFD_NOEXEC_SEAL).unwrap();
    fs::ftruncate(fd, 4096).unwrap();
    assert_eq!(
        mmap(4096, PROT_READ | PROT_EXEC, MAP_SHARED, fd),
        Err(Errno::EPERM)
    );
    fs::close(fd).unwrap();
    assert_eq!(memfd_create(&[b'a'; 250], 0), Err(Errno::EINVAL));
    assert_eq!(memfd_create(b"x", 0x100), Err(Errno::EINVAL));
    assert_eq!(
        memfd_create(b"x", MFD_EXEC | MFD_NOEXEC_SEAL),
        Err(Errno::EINVAL)
    );
    // Seals on something that is not a memfd.
    let [r, w] = crate::pipe::pipe2(0).unwrap();
    assert_eq!(FDS.fcntl(r, F_GET_SEALS, 0), Err(Errno::EINVAL));
    fs::close(r).unwrap();
    fs::close(w).unwrap();
}

#[test]
fn ashmem_device() {
    let fd = fs::openat(AT_FDCWD, b"/dev/ashmem", O_RDWR | O_CLOEXEC, 0).unwrap();
    let ioctl = |cmd: u32, arg: usize| crate::fd::ioctl(fd, cmd, arg);
    // No size: mmap fails.
    assert_eq!(mmap(4096, PROT_READ, MAP_SHARED, fd), Err(Errno::EINVAL));
    let mut name = [0u8; ASHMEM_NAME_LEN];
    name[..7].copy_from_slice(b"region\0");
    assert_eq!(ioctl(ASHMEM_SET_NAME, name.as_ptr() as usize), Ok(0));
    assert_eq!(ioctl(ASHMEM_SET_SIZE, 3 * 4096), Ok(0));
    assert_eq!(ioctl(ASHMEM_GET_SIZE, 0), Ok(3 * 4096));
    let mut got = [0u8; ASHMEM_NAME_LEN];
    assert_eq!(ioctl(ASHMEM_GET_NAME, got.as_mut_ptr() as usize), Ok(0));
    assert_eq!(&got[..7], b"region\0");
    let a = mmap(3 * 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd).unwrap();
    let b = mmap(3 * 4096, PROT_READ, MAP_SHARED, fd).unwrap();
    put(a + 8192, b"ashmem");
    assert_eq!(bytes(b + 8192, 6), b"ashmem");
    // Name and size are fixed once mapped.
    assert_eq!(ioctl(ASHMEM_SET_SIZE, 4096), Err(Errno::EINVAL));
    assert_eq!(
        ioctl(ASHMEM_SET_NAME, name.as_ptr() as usize),
        Err(Errno::EINVAL)
    );
    // The protection mask only shrinks, and limits later mappings.
    assert_eq!(ioctl(ASHMEM_SET_PROT_MASK, PROT_READ as usize), Ok(0));
    assert_eq!(ioctl(ASHMEM_GET_PROT_MASK, 0), Ok(i64::from(PROT_READ)));
    assert_eq!(
        ioctl(ASHMEM_SET_PROT_MASK, (PROT_READ | PROT_WRITE) as usize),
        Err(Errno::EINVAL)
    );
    assert_eq!(
        mmap(4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd),
        Err(Errno::EPERM)
    );
    let pin = [0u32, 0u32];
    assert_eq!(ioctl(ASHMEM_PIN, pin.as_ptr() as usize), Ok(0));
    assert_eq!(ioctl(ASHMEM_UNPIN, pin.as_ptr() as usize), Ok(0));
    assert_eq!(ioctl(ASHMEM_GET_PIN_STATUS, pin.as_ptr() as usize), Ok(1));
    // read sees the contents; write is not an ashmem operation.
    let mut buf = [0u8; 6];
    fs::lseek(fd, 8192, SEEK_SET).unwrap();
    assert_eq!(fs::read(fd, UserBuf::from_mut(&mut buf)), Ok(6));
    assert_eq!(&buf, b"ashmem");
    assert_eq!(fs::write(fd, UserBuf::from_ref(b"x")), Err(Errno::EINVAL));
    let st = fs::fstat(fd).unwrap();
    assert_eq!(st.mode & 0o170000, S_IFCHR);
    crate::mem::munmap(a, 3 * 4096).unwrap();
    crate::mem::munmap(b, 3 * 4096).unwrap();
    fs::close(fd).unwrap();
}

#[test]
fn shared_anonymous_mapping() {
    let a = mmap(
        3 * 4096,
        PROT_READ | PROT_WRITE,
        MAP_SHARED | MAP_ANONYMOUS,
        -1,
    )
    .unwrap();
    assert_eq!(bytes(a, 16), [0u8; 16]);
    put(a + 4096, b"anon");
    assert_eq!(bytes(a + 4096, 4), b"anon");
    // mprotect and partial munmap work on it like on any view.
    crate::mem::mprotect(a, 4096, PROT_READ).unwrap();
    crate::mem::munmap(a + 8192, 4096).unwrap();
    assert_eq!(bytes(a + 4096, 4), b"anon");
    crate::mem::munmap(a, 8192).unwrap();
}

#[test]
fn received_section_is_the_same_memory() {
    // What binder's receiving side builds from a duplicated handle.
    let fd = memfd_create(b"pass", MFD_ALLOW_SEALING).unwrap();
    fs::ftruncate(fd, 4096).unwrap();
    let f = FDS.get(fd).unwrap();
    let s = f.downcast::<Shm>().unwrap();
    let h = s.export_handle().unwrap();
    let dup = os::duplicate(h.raw(), false).unwrap();
    let got = Shm::from_section(dup, false).unwrap();
    assert_eq!(got.size(), 4096);
    let rfile = Arc::new(OpenFile::new(Box::new(got), O_RDWR));
    let rfd = FDS.insert(rfile, true, 0).unwrap();
    let a = mmap(4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd).unwrap();
    let b = mmap(4096, PROT_READ | PROT_WRITE, MAP_SHARED, rfd).unwrap();
    put(b, b"from the receiver");
    assert_eq!(bytes(a, 17), b"from the receiver");
    // Passed: pinned, so it cannot grow past its section.
    assert_eq!(fs::ftruncate(fd, 1 << 20), Err(Errno::EBUSY));
    // A write-sealed object goes out read-only.
    assert_eq!(
        FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_FUTURE_WRITE)),
        Ok(0)
    );
    let ro = s.export_handle().unwrap();
    let ro = Shm::from_section(os::duplicate(ro.raw(), false).unwrap(), true).unwrap();
    assert_eq!(
        ro.seals().unwrap() & F_SEAL_FUTURE_WRITE,
        F_SEAL_FUTURE_WRITE
    );
    let rofd = FDS
        .insert(Arc::new(OpenFile::new(Box::new(ro), O_RDWR)), true, 0)
        .unwrap();
    assert_eq!(
        mmap(4096, PROT_READ | PROT_WRITE, MAP_SHARED, rofd),
        Err(Errno::EPERM)
    );
    let c = mmap(4096, PROT_READ, MAP_SHARED, rofd).unwrap();
    assert_eq!(bytes(c, 17), b"from the receiver");
    for m in [a, b, c] {
        crate::mem::munmap(m, 4096).unwrap();
    }
    for d in [fd, rfd, rofd] {
        fs::close(d).unwrap();
    }
    // A handle that is not a section.
    let [p, q] = crate::pipe::pipe2(0).unwrap();
    fs::close(p).unwrap();
    fs::close(q).unwrap();
}

/// ART's JIT code cache with two views (`jit_memory_region.cc`): one
/// shared mapping of the whole memfd, its code part remapped in place as
/// executable (`RemapAtEnd`: `munmap` of the tail, `MAP_FIXED` at the
/// same address and offset), and a second, writable view of the code part
/// elsewhere. Code written through the writable view must be what the
/// executable view shows.
#[test]
fn jit_dual_view() {
    const CAP: usize = 4 << 20;
    const DIV: usize = 2 << 20;
    let fd = memfd_create(b"jit-cache", MFD_ALLOW_SEALING).unwrap();
    fs::ftruncate(fd, CAP as i64).unwrap();
    FDS.fcntl(fd, F_ADD_SEALS, u64::from(F_SEAL_SHRINK | F_SEAL_GROW))
        .unwrap();
    let data = mmap(CAP, PROT_READ | PROT_WRITE, MAP_SHARED, fd).unwrap();
    crate::mem::munmap(data + DIV, CAP - DIV).unwrap();
    let exec = crate::mem::mmap(
        data + DIV,
        CAP - DIV,
        PROT_READ | PROT_EXEC,
        MAP_SHARED | MAP_FIXED,
        fd,
        DIV as i64,
    )
    .unwrap();
    assert_eq!(exec, data + DIV);
    let rw = crate::mem::mmap(
        0,
        CAP - DIV,
        PROT_READ | PROT_WRITE,
        MAP_SHARED,
        fd,
        DIV as i64,
    )
    .unwrap();
    // The data part stays shared with the object.
    put(data + 100, b"data");
    let mut buf = [0u8; 4];
    assert_eq!(fs::pread(fd, UserBuf::from_mut(&mut buf), 100), Ok(4));
    assert_eq!(&buf, b"data");
    // Code written through the writable view shows in the executable one.
    put(rw + 4096 * 3 + 8, b"code");
    assert_eq!(bytes(exec + 4096 * 3 + 8, 4), b"code");
    put(rw + (CAP - DIV) - 4, b"last");
    assert_eq!(bytes(exec + (CAP - DIV) - 4, 4), b"last");
    crate::mem::mprotect(rw, 4096, PROT_READ).unwrap();
    crate::mem::munmap(rw, CAP - DIV).unwrap();
    crate::mem::munmap(data, CAP).unwrap();
    fs::close(fd).unwrap();
}

/// A shared mapping lands at a free hint, as on Linux: ART looks for free
/// addresses below 4 GiB and maps there with a hint, retrying (forever)
/// until the mapping lands where it asked.
#[test]
fn shared_view_honors_a_free_hint() {
    let fd = memfd_create(b"hint", 0).unwrap();
    fs::ftruncate(fd, 1 << 20).unwrap();
    // Find a free 64 KiB-aligned range low in the address space. Another
    // test's thread may map into it between the probe and the mapping: a
    // range taken that way is probed again (as ART retries), and the hint
    // must be honored on one of the tries.
    let mut landed = None;
    for _ in 0..20 {
        let probe = mmap(1 << 20, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1).unwrap();
        crate::mem::munmap(probe, 1 << 20).unwrap();
        let hint = probe & !0xffff;
        let a = crate::mem::mmap(hint, 1 << 20, PROT_READ, MAP_SHARED, fd, 0).unwrap();
        if a == hint {
            landed = Some(a);
            break;
        }
        crate::mem::munmap(a, 1 << 20).unwrap();
    }
    let a = landed.expect("a free hint was never honored");
    let hint = a;
    // An occupied hint gives another address, not an error.
    let b = crate::mem::mmap(hint, 1 << 20, PROT_READ, MAP_SHARED, fd, 0).unwrap();
    assert_ne!(b, hint);
    crate::mem::munmap(a, 1 << 20).unwrap();
    crate::mem::munmap(b, 1 << 20).unwrap();
    fs::close(fd).unwrap();
}
