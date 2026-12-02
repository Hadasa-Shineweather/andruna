//! The JIT on hand-encoded arm64 code: arithmetic, floating point, calls
//! into host functions, calls from x64 into guest code (the execute-fault
//! entry), nesting in both directions, exclusive accesses from several
//! threads, and loads from the process's memory.
//!
//! Runs on the gnullvm target (`cargo test -p andruna-xlate --target
//! x86_64-pc-windows-gnullvm`); elsewhere the crate is empty.

#![cfg(all(target_arch = "x86_64", target_env = "gnu"))]

use windows::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};

/// Guest code at a fresh read-write (not executable) page, registered as
/// guest code.
fn guest(words: &[u32]) -> u64 {
    // SAFETY: a fresh private mapping that the test keeps for its life.
    let p = unsafe { VirtualAlloc(None, 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as u64;
    assert_ne!(p, 0);
    for (i, w) in words.iter().enumerate() {
        // SAFETY: inside the page above.
        unsafe { ((p + 4 * i as u64) as *mut u32).write(*w) };
    }
    andruna_xlate::register_code(p, p + 4096, "test");
    p
}

const RET: u32 = 0xd65f03c0;

fn call(f: u64, args: &[u64]) -> u64 {
    let mut x = [0u64; 8];
    x[..args.len()].copy_from_slice(args);
    andruna_xlate::call(f, &x, &[[0; 2]; 8]).x0
}

#[test]
fn integer_and_float() {
    let add = guest(&[0x8b010000, RET]);
    assert_eq!(call(add, &[3, 4]), 7);
    let fadd = guest(&[0x1e612800, RET]);
    let mut v = [[0u64; 2]; 8];
    v[0][0] = 1.5f64.to_bits();
    v[1][0] = 2.25f64.to_bits();
    let r = andruna_xlate::call(fadd, &[0; 8], &v);
    assert_eq!(f64::from_bits(r.v0[0]), 3.75);
}

extern "sysv64" fn host_mul(a: u64, b: u64, f: u64) -> u64 {
    a * b + f
}

/// x0 * x1 through a host function whose address is in x2.
fn guest_calls_x2() -> u64 {
    guest(&[0xa9bf7bfd, 0x910003fd, 0xd63f0040, 0xa8c17bfd, RET])
}

#[test]
fn guest_calls_host() {
    let g = guest_calls_x2();
    assert_eq!(
        call(g, &[6, 7, host_mul as usize as u64]),
        42 + host_mul as usize as u64
    );
}

#[test]
fn host_calls_guest_through_the_execute_fault() {
    andruna_xlate::install_handler();
    let add = guest(&[0x8b010000, RET]);
    // SAFETY: guest code with the System V convention, entered through the
    // translator's exception hook.
    let f: extern "sysv64" fn(u64, u64) -> u64 = unsafe { core::mem::transmute(add as usize) };
    assert_eq!(f(40, 2), 42);
    assert_eq!(f(u64::MAX, 1), 0);
}

static mut INNER: u64 = 0;

/// Host function that calls guest code (`INNER`) as a function pointer.
extern "sysv64" fn host_calls_back(a: u64, b: u64, _f: u64) -> u64 {
    // SAFETY: a guest function, entered through the exception hook.
    let g: extern "sysv64" fn(u64, u64) -> u64 = unsafe { core::mem::transmute(INNER as usize) };
    g(a, b) + 1000
}

#[test]
fn nested_calls_both_ways() {
    andruna_xlate::install_handler();
    let add = guest(&[0x8b010000, RET]);
    // SAFETY: written before any reader runs.
    unsafe { INNER = add };
    let outer = guest_calls_x2();
    assert_eq!(call(outer, &[5, 6, host_calls_back as usize as u64]), 1011);
    // Called from x64 too: x64 -> guest -> host -> guest.
    // SAFETY: as above.
    let f: extern "sysv64" fn(u64, u64, u64) -> u64 =
        unsafe { core::mem::transmute(outer as usize) };
    assert_eq!(f(1, 2, host_calls_back as usize as u64), 1003);
}

#[test]
fn exclusive_increments_from_threads() {
    // x0 = counter address, x1 = iterations: ldaxr/stlxr loop.
    let inc = guest(&[
        0xc85ffc02, 0x91000442, 0xc803fc02, 0x35ffffa3, 0xf1000421, 0x54ffff61, RET,
    ]);
    let counter = Box::leak(Box::new(0u64)) as *mut u64 as u64;
    let threads: Vec<_> = (0..4)
        .map(|_| std::thread::spawn(move || call(inc, &[counter, 100_000])))
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    // SAFETY: the threads have finished.
    assert_eq!(unsafe { *(counter as *const u64) }, 400_000);
}

#[test]
fn loads_from_process_memory() {
    let ld = guest(&[0xf9400000, RET]);
    let v = Box::new(0x1122_3344_5566_7788u64);
    assert_eq!(call(ld, &[&*v as *const u64 as u64]), 0x1122_3344_5566_7788);
}

#[test]
fn entry_stub_calls_guest_code_without_the_fault() {
    let add = guest(&[0x8b010000, RET]);
    let stub = andruna_xlate::entry_stub(add);
    assert_ne!(stub, add);
    assert_eq!(andruna_xlate::entry_stub(add), stub, "one stub per target");
    // SAFETY: an entry stub with the System V convention.
    let f: extern "sysv64" fn(u64, u64) -> u64 = unsafe { core::mem::transmute(stub as usize) };
    assert_eq!(f(40, 2), 42);
}

static mut CALLBACK_SEEN: u64 = 0;

/// Receives a guest function as its first argument and calls it.
extern "sysv64" fn host_calls_its_argument(cb: u64, a: u64) -> u64 {
    // SAFETY: written before any reader runs (one test uses it).
    unsafe { CALLBACK_SEEN = cb };
    // SAFETY: a guest function (or its entry stub), System V convention.
    let f: extern "sysv64" fn(u64, u64) -> u64 = unsafe { core::mem::transmute(cb as usize) };
    f(a, 5)
}

#[test]
fn guest_functions_passed_to_the_host_become_entry_stubs() {
    andruna_xlate::install_handler();
    let add = guest(&[0x8b010000, RET]);
    andruna_xlate::register_functions(&[add]);
    let g = guest_calls_x2();
    let r = call(g, &[add, 37, host_calls_its_argument as usize as u64]);
    assert_eq!(r, 42);
    // SAFETY: written by the host function above, on this thread.
    let seen = unsafe { CALLBACK_SEEN };
    assert_eq!(
        seen,
        andruna_xlate::entry_stub(add),
        "the host got the stub"
    );
}
