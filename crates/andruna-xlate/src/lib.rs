//! `andruna-xlate`: runs arm64-only Android native code in an x64 process
//! (ADR 0118).
//!
//! - Guest arm64 code runs in a dynarmic JIT (A64 frontend, x64 backend),
//!   one per thread, on the process's own memory: guest addresses are host
//!   addresses (`cpu.rs`, `cpp/xlate_jit.cpp`).
//! - A jump from guest code to an address outside guest code is a call to
//!   a host function: system libraries (libc, liblog, libandroid, GLES,
//!   the JNI function table...) are never translated; their x64
//!   implementations run with the AAPCS64 arguments mapped to System V.
//!   The few functions whose interfaces differ between the two
//!   architectures have overrides (`overrides.rs`, `vararg.rs`,
//!   `syscall.rs`, `signal.rs`).
//! - x64 code calling guest code (initializers, `JNI_OnLoad`, native
//!   methods, callbacks, thread start routines) faults on the
//!   non-executable guest page and is redirected into the JIT (`entry.rs`).
//! - Guest faults become guest signals (`signal.rs`).
//! - Per library build id, entry points are kept on disk for
//!   ahead-of-time translation (`cache.rs`).
//!
//! The crate does nothing on other targets (arm64 Windows runs arm64 code
//! natively), and nothing when built with `ANDRUNA_XLATE_SKIP`.

#[cfg(xlate_jit)]
mod asm;
#[cfg(xlate_jit)]
pub mod cache;
#[cfg(xlate_jit)]
mod cpu;
#[cfg(xlate_jit)]
mod entry;
#[cfg(xlate_jit)]
mod ffi;
#[cfg(xlate_jit)]
mod intrinsics;
#[cfg(xlate_jit)]
mod overrides;
#[cfg(xlate_jit)]
mod registry;
#[cfg(xlate_jit)]
mod signal;
#[cfg(xlate_jit)]
mod syscall;
#[cfg(xlate_jit)]
mod vararg;

#[cfg(xlate_jit)]
pub use cpu::GuestRet;
#[cfg(xlate_jit)]
pub use entry::{Disposition, call, handle_exception};
#[cfg(xlate_jit)]
pub use overrides::{HWCAP, HWCAP2};
#[cfg(xlate_jit)]
pub use registry::Hooks;

/// True when this build can run arm64 code.
pub const fn available() -> bool {
    cfg!(xlate_jit)
}

/// Installs the loader's hooks (host symbol lookup, thread pointer).
#[cfg(xlate_jit)]
pub fn set_hooks(h: Hooks) {
    registry::set_hooks(h);
}

/// Registers a loaded guest library: its executable ranges (which become
/// guest code) and its build id (the cache key). Returns the entry points
/// known from earlier runs.
#[cfg(xlate_jit)]
pub fn register_module(
    name: &str,
    build_id: &str,
    start: u64,
    end: u64,
    code: &[(u64, u64)],
) -> Vec<u64> {
    for &(s, e) in code {
        registry::register_code(s, e, name);
    }
    cache::module_loaded(start, end, build_id)
}

/// Unregisters a guest library being unmapped.
#[cfg(xlate_jit)]
pub fn unregister_module(start: u64, code: &[(u64, u64)]) {
    for &(s, _) in code {
        registry::unregister_code(s);
    }
    cache::module_unloaded(start);
}

/// Marks `[start, end)` as guest code (code a guest JIT generated).
#[cfg(xlate_jit)]
pub fn register_code(start: u64, end: u64, name: &str) {
    registry::register_code(start, end, name);
}

/// True when `addr` lies in guest arm64 code.
#[cfg(xlate_jit)]
pub fn is_guest_code(addr: u64) -> bool {
    registry::is_code(addr)
}

/// The arm64 TLS descriptor resolvers for the loader: static TLS,
/// dynamic TLS, and undefined weak symbols.
#[cfg(xlate_jit)]
pub fn tlsdesc_resolvers() -> (u64, u64, u64) {
    let a = |n| intrinsics::address(n).expect("intrinsic");
    (
        a("__xlate_tlsdesc_static"),
        a("__xlate_tlsdesc_dynamic"),
        a("__xlate_tlsdesc_undefined_weak"),
    )
}

/// Installs a first vectored exception handler that runs
/// [`handle_exception`], for processes without the loader's handler
/// (tests, tools).
#[cfg(xlate_jit)]
pub fn install_handler() {
    use std::sync::Once;
    use windows::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_POINTERS,
    };
    static ONCE: Once = Once::new();
    unsafe extern "system" fn veh(ep: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: called by the system with valid records.
        match unsafe { handle_exception(ep) } {
            Disposition::Continue => -1,
            _ => 0,
        }
    }
    ONCE.call_once(|| {
        // SAFETY: a valid handler that is never removed.
        let h = unsafe { AddVectoredExceptionHandler(1, Some(veh)) };
        assert!(!h.is_null());
    });
}

/// Saves the translation cache's records (at process exit).
#[cfg(xlate_jit)]
pub fn flush_cache() {
    cache::flush();
}
