//! System calls made by guest arm64 code directly: the `syscall()`
//! function and the `svc #0` instruction. Numbers are mapped from the
//! arm64 table to the x86_64 one and the call goes to the host's
//! `syscall()` (andruna-lx). Calls whose arguments differ in layout
//! (`fstat`, `newfstatat`) or that have no counterpart fail with ENOSYS.

use crate::cpu::{self, Cpu};
use crate::ffi::XlCallRegs;
use crate::intrinsics::ret;
use crate::overrides::{flags_to_host, host};

const ENOSYS: i64 = 38;

/// (arm64 number, x86_64 number).
const MAP: &[(u32, u32)] = &[
    (17, 79),   // getcwd
    (19, 290),  // eventfd2
    (20, 291),  // epoll_create1
    (23, 32),   // dup
    (24, 292),  // dup3
    (25, 72),   // fcntl
    (29, 16),   // ioctl
    (34, 258),  // mkdirat
    (35, 263),  // unlinkat
    (48, 269),  // faccessat
    (56, 257),  // openat
    (57, 3),    // close
    (59, 293),  // pipe2
    (62, 8),    // lseek
    (63, 0),    // read
    (64, 1),    // write
    (65, 19),   // readv
    (66, 20),   // writev
    (67, 17),   // pread64
    (68, 18),   // pwrite64
    (73, 271),  // ppoll
    (78, 267),  // readlinkat
    (82, 74),   // fsync
    (93, 60),   // exit
    (94, 231),  // exit_group
    (98, 202),  // futex
    (99, 273),  // set_robust_list
    (101, 35),  // nanosleep
    (113, 228), // clock_gettime
    (114, 229), // clock_getres
    (115, 230), // clock_nanosleep
    (122, 203), // sched_setaffinity
    (123, 204), // sched_getaffinity
    (124, 24),  // sched_yield
    (129, 62),  // kill
    (130, 200), // tkill
    (131, 234), // tgkill
    (132, 131), // sigaltstack
    (135, 14),  // rt_sigprocmask
    (140, 141), // setpriority
    (141, 140), // getpriority
    (160, 63),  // uname
    (167, 157), // prctl
    (168, 309), // getcpu
    (169, 96),  // gettimeofday
    (172, 39),  // getpid
    (173, 110), // getppid
    (174, 102), // getuid
    (175, 107), // geteuid
    (176, 104), // getgid
    (177, 108), // getegid
    (178, 186), // gettid
    (198, 41),  // socket
    (203, 42),  // connect
    (206, 44),  // sendto
    (207, 45),  // recvfrom
    (214, 12),  // brk
    (215, 11),  // munmap
    (216, 25),  // mremap
    (222, 9),   // mmap
    (226, 10),  // mprotect
    (227, 26),  // msync
    (233, 28),  // madvise
    (241, 298), // perf_event_open
    (261, 302), // prlimit64
    (270, 310), // process_vm_readv
    (278, 318), // getrandom
    (279, 319), // memfd_create
    (283, 324), // membarrier
];

pub fn to_host(nr: u64) -> Option<u64> {
    let nr = u32::try_from(nr).ok()?;
    MAP.binary_search_by_key(&nr, |e| e.0)
        .ok()
        .map(|i| u64::from(MAP[i].1))
}

fn set_errno(e: i64) {
    if let Some(f) = crate::registry::host_symbol("__errno") {
        let p = cpu::call_host_ints(f, &[]) as *mut i32;
        // SAFETY: bionic's __errno() returns the thread's errno slot.
        unsafe { *p = e as i32 };
    }
}

fn errno() -> i64 {
    match crate::registry::host_symbol("__errno") {
        // SAFETY: as in set_errno.
        Some(f) => i64::from(unsafe { *(cpu::call_host_ints(f, &[]) as *const i32) }),
        None => ENOSYS,
    }
}

/// Converts arguments whose values differ; the host number and arguments.
fn convert(nr: u64, args: &mut [u64; 6]) -> Option<u64> {
    let h = to_host(nr)?;
    match nr {
        56 => args[2] = flags_to_host(args[2]),
        25 if args[1] == 4 => args[2] = flags_to_host(args[2]),
        _ => {}
    }
    Some(h)
}

/// `syscall(nr, ...)` from guest code.
pub fn syscall_override(cpu: &mut Cpu, c: &XlCallRegs) {
    let mut args = [c.x[1], c.x[2], c.x[3], c.x[4], c.x[5], c.x[6]];
    let Some(h) = convert(c.x[0], &mut args) else {
        set_errno(ENOSYS);
        ret(cpu, c, u64::MAX);
        return;
    };
    let mut a = vec![h];
    a.extend_from_slice(&args);
    let r = cpu::call_host_ints(host("syscall"), &a);
    ret(cpu, c, r);
}

/// `svc #imm` in guest code: x8 is the number, x0-x5 the arguments, the
/// result (or -errno) goes to x0.
pub fn raw_svc(cpu: &mut Cpu, imm: u32) {
    let nr = cpu.reg(8);
    let mut args = [0u64; 6];
    for (i, a) in args.iter_mut().enumerate() {
        *a = cpu.reg(i as u32);
    }
    let r = match (
        imm,
        convert(nr, &mut args),
        crate::registry::host_symbol("syscall"),
    ) {
        (0, Some(h), Some(f)) => {
            let mut a = vec![h];
            a.extend_from_slice(&args);
            let r = cpu::call_host_ints(f, &a) as i64;
            if r == -1 { -errno() } else { r }
        }
        _ => -ENOSYS,
    };
    cpu.set_reg(0, r as u64);
}

#[cfg(test)]
mod tests {
    #[test]
    fn table_is_sorted_and_maps() {
        assert!(super::MAP.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(super::to_host(178), Some(186));
        assert_eq!(super::to_host(98), Some(202));
        assert_eq!(super::to_host(79), None);
    }
}
