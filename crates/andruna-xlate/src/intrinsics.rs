//! Intrinsics: functions of the translator that guest code calls at
//! addresses of a reserved page (not guest code, not host code). Slot 0
//! is the return address of every entry into guest code.

use std::sync::OnceLock;

use windows::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READONLY, VirtualAlloc};

use crate::cpu::{Cpu, GuestRet};
use crate::ffi::XlCallRegs;

/// An intrinsic or override: called with the guest's call registers; it
/// sets the results and the PC (usually through [`ret`]).
pub type Handler = fn(&mut Cpu, &XlCallRegs);

const SLOT: u64 = 16;

struct Page {
    base: u64,
    handlers: Vec<(&'static str, Handler)>,
}

fn page() -> &'static Page {
    static P: OnceLock<Page> = OnceLock::new();
    P.get_or_init(|| {
        // SAFETY: a fresh read-only page that is never freed; its contents
        // are never executed (the JIT treats it as host addresses).
        let base = unsafe { VirtualAlloc(None, 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READONLY) };
        assert!(!base.is_null(), "andruna-xlate: intrinsic page");
        let handlers: Vec<(&'static str, Handler)> = vec![
            ("__xlate_return", unreachable_return),
            ("__xlate_tlsdesc_static", tlsdesc_static),
            ("__xlate_tlsdesc_dynamic", tlsdesc_dynamic),
            ("__xlate_tlsdesc_undefined_weak", tlsdesc_undefined_weak),
            ("__xlate_sigreturn", crate::signal::sigreturn),
        ];
        assert!(handlers.len() as u64 * SLOT <= 4096);
        Page {
            base: base as u64,
            handlers,
        }
    })
}

/// The address guest code returns to at the end of an entry.
pub fn return_address() -> u64 {
    page().base
}

/// The address of the intrinsic `name`.
pub fn address(name: &str) -> Option<u64> {
    let p = page();
    p.handlers
        .iter()
        .position(|(n, _)| *n == name)
        .map(|i| p.base + i as u64 * SLOT)
}

/// The intrinsic at `addr`.
pub fn at(addr: u64) -> Option<Handler> {
    let p = page();
    let off = addr.checked_sub(p.base)?;
    if off % SLOT != 0 {
        return None;
    }
    p.handlers.get((off / SLOT) as usize).map(|h| h.1)
}

/// Returns `x0` to the caller (x1, v0, v1 left as they are).
pub fn ret(cpu: &mut Cpu, c: &XlCallRegs, x0: u64) {
    let r = GuestRet {
        x0,
        x1: c.x[1],
        v0: [c.v[0], c.v[1]],
        v1: [c.v[2], c.v[3]],
    };
    cpu.set_return(&r, c.lr);
}

fn unreachable_return(_: &mut Cpu, _: &XlCallRegs) {
    unreachable!("the run loop handles the return address")
}

// ---- TLS descriptors (AAPCS64: x0 = descriptor, returns the offset from
// TPIDR_EL0 in x0, every other register preserved) ------------------------
//
// The guest's TPIDR_EL0 is the x64 thread pointer, so the offsets are those
// of the x64 TLS layout.

fn tlsdesc_static(cpu: &mut Cpu, c: &XlCallRegs) {
    // SAFETY: x0 points at the two-word descriptor the loader wrote.
    let off = unsafe { ((c.x[0] + 8) as *const u64).read() };
    ret(cpu, c, off);
}

fn tlsdesc_undefined_weak(cpu: &mut Cpu, c: &XlCallRegs) {
    // SAFETY: as above.
    let a = unsafe { ((c.x[0] + 8) as *const u64).read() };
    // tp + result == the addend (the address of an undefined weak symbol).
    ret(cpu, c, a.wrapping_sub(crate::registry::thread_pointer()));
}

fn tlsdesc_dynamic(cpu: &mut Cpu, c: &XlCallRegs) {
    // SAFETY: as above; the argument is the loader's
    // [generation, module, offset] block.
    let arg = unsafe { ((c.x[0] + 8) as *const u64).read() };
    // SAFETY: the loader's argument block (three words).
    let (module, off) = unsafe {
        (
            ((arg + 8) as *const u64).read(),
            ((arg + 16) as *const u64).read(),
        )
    };
    let ti = [module, off];
    let addr = match crate::registry::host_symbol("__tls_get_addr") {
        Some(f) => crate::cpu::call_host_ints(f, &[ti.as_ptr() as u64]),
        None => 0,
    };
    ret(cpu, c, addr.wrapping_sub(crate::registry::thread_pointer()));
}
