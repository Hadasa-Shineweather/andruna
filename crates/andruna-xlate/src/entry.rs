//! Entries from x64 code into guest arm64 code, and the exception hook.
//!
//! Guest arm64 code is mapped readable but not executable. When x64 code
//! calls a guest function (an initializer, `JNI_OnLoad`, a native method,
//! a `qsort` comparator, a thread's start routine, a signal handler), the
//! call faults with an execute access violation at the guest address. The
//! hook redirects the thread to `xlate_enter_guest` with the target in
//! r11, at the call's entry state: the System V arguments are still in
//! their registers and on the stack. The guest function runs in this
//! thread's JIT and its results come back in rax, rdx, xmm0 and xmm1.

use windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;

use crate::asm::{self, EntryFrame};
use crate::cpu::{self, GuestRet};
use crate::registry;

/// What the caller of [`handle_exception`] does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Continue at the (changed) context.
    Continue,
    /// Let the system search the frame-based handlers (a fault in the
    /// JIT's code, which its own handler resolves). Other vectored
    /// handling, such as Linux signal delivery, must not take it.
    Search,
    /// Not the translator's.
    NotMine,
}

const ACCESS_VIOLATION: u32 = 0xC000_0005;

/// Classifies and, where it is the translator's, handles an exception.
///
/// # Safety
///
/// `ep` is the exception information Windows passed to a vectored
/// exception handler, and the call is made from that handler.
pub unsafe fn handle_exception(ep: *mut EXCEPTION_POINTERS) -> Disposition {
    // SAFETY: the system passes valid, writable records.
    let (rec, ctx) = unsafe { (&*(*ep).ExceptionRecord, &mut *(*ep).ContextRecord) };
    let code = rec.ExceptionCode.0 as u32;
    if code == ACCESS_VIOLATION {
        if asm::fixup_probe_fault(ctx) {
            return Disposition::Continue;
        }
        if rec.NumberParameters >= 2
            && rec.ExceptionInformation[0] == 8
            && rec.ExceptionInformation[1] as u64 == ctx.Rip
            && registry::is_code(ctx.Rip)
        {
            ctx.R11 = ctx.Rip;
            ctx.Rip = asm::xlate_enter_guest as usize as u64;
            return Disposition::Continue;
        }
    }
    if registry::in_jit_code(ctx.Rip) {
        return Disposition::Search;
    }
    Disposition::NotMine
}

/// Called by `xlate_enter_guest`.
#[unsafe(no_mangle)]
unsafe extern "sysv64" fn xlate_enter_rust(f: *mut EntryFrame) {
    let r = std::panic::catch_unwind(|| {
        // SAFETY: the stub passes its frame on its stack.
        let f = unsafe { &mut *f };
        // SAFETY: the caller's stack arguments: at least the return
        // address's frame lies above, so 16 words can be read.
        let st = unsafe { core::slice::from_raw_parts(f.stack as *const u64, 16) };
        let x = [
            f.gpr[0], f.gpr[1], f.gpr[2], f.gpr[3], f.gpr[4], f.gpr[5], st[0], st[1],
        ];
        crate::cache::record_entry(f.target);
        let r = cpu::current().call(f.target, &x, &f.xmm, &st[2..]);
        f.rax = r.x0;
        f.rdx = r.x1;
        f.xmm0 = r.v0;
        f.xmm1 = r.v1;
    });
    if r.is_err() {
        eprintln!("[andruna-xlate] panic while running guest code");
        std::process::abort();
    }
}

/// Calls guest function `target` with integer arguments `x` and vector
/// arguments `v` on this thread.
pub fn call(target: u64, x: &[u64; 8], v: &[[u64; 2]; 8]) -> GuestRet {
    cpu::current().call(target, x, v, &[])
}
