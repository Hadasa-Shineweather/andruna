//! Entry stubs: x64 code that calls a guest function without the execute
//! fault. A stub loads its target into r11 and jumps to the entry stub
//! `xlate_enter_guest`, which is where the fault path redirects too.
//!
//! Stubs are made in blocks: a code page of 256 fixed stubs (read and
//! execute), each reading its target from a slot of the data page that
//! follows (read and write). Giving out a stub only writes a slot, so
//! code is never modified.
//!
//! The loader hands stubs to x64 callers of `dlsym` for guest functions;
//! `RegisterNatives` from guest code registers stubs (jni.rs).

use std::collections::HashMap;
use std::sync::Mutex;

use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_PROTECTION_FLAGS, PAGE_READWRITE,
    VirtualAlloc, VirtualProtect,
};

use crate::asm;

const PAGE: u64 = 4096;
const STUB: u64 = 16;
const PER_BLOCK: u64 = 256;

struct Stubs {
    by_target: Option<HashMap<u64, u64>>,
    /// The current block's code page and the next free index.
    block: Option<(u64, u64)>,
}

static STUBS: Mutex<Stubs> = Mutex::new(Stubs {
    by_target: None,
    block: None,
});

/// A new block: 256 stubs in the code page, slot 0 of the data page holds
/// the address of `xlate_enter_guest`, slots 1..=256 the targets.
fn new_block() -> Option<u64> {
    // SAFETY: a fresh private mapping of two pages, never freed (stubs
    // stay valid for the life of the process).
    let base = unsafe {
        VirtualAlloc(
            None,
            2 * PAGE as usize,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
        )
    } as u64;
    if base == 0 {
        return None;
    }
    let data = base + PAGE;
    let mut code = [0u8; PAGE as usize];
    for i in 0..PER_BLOCK {
        let at = i * STUB;
        let slot = data + 8 * (i + 1);
        // mov r11, [rip + rel32]: 4c 8b 1d rel32 (rip = at + 7)
        let rel = (slot as i64 - (base + at + 7) as i64) as i32;
        let c = &mut code[at as usize..(at + STUB) as usize];
        c[..3].copy_from_slice(&[0x4c, 0x8b, 0x1d]);
        c[3..7].copy_from_slice(&rel.to_le_bytes());
        // jmp [rip + rel32]: ff 25 rel32 (rip = at + 13), to data slot 0
        let rel = (data as i64 - (base + at + 13) as i64) as i32;
        c[7..9].copy_from_slice(&[0xff, 0x25]);
        c[9..13].copy_from_slice(&rel.to_le_bytes());
        c[13..16].copy_from_slice(&[0xcc, 0xcc, 0xcc]);
    }
    // SAFETY: both pages were just mapped read-write and are not yet used.
    unsafe {
        core::ptr::copy_nonoverlapping(code.as_ptr(), base as *mut u8, code.len());
        (data as *mut u64).write(asm::xlate_enter_guest as usize as u64);
    }
    let mut old = PAGE_PROTECTION_FLAGS(0);
    // SAFETY: the code page of this block, complete.
    unsafe {
        VirtualProtect(
            base as *const core::ffi::c_void,
            PAGE as usize,
            PAGE_EXECUTE_READ,
            &mut old,
        )
    }
    .ok()?;
    Some(base)
}

/// An x64-callable entry for guest function `target` (`target` itself
/// when it is not guest code or no stub can be made).
pub fn entry_stub(target: u64) -> u64 {
    if !crate::registry::is_code(target) {
        return target;
    }
    let mut s = STUBS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&st) = s.by_target.as_ref().and_then(|m| m.get(&target)) {
        return st;
    }
    let (base, next) = match s.block {
        Some((b, n)) if n < PER_BLOCK => (b, n),
        _ => match new_block() {
            Some(b) => (b, 0),
            None => return target,
        },
    };
    // SAFETY: slot `next + 1` of this block's data page (read-write).
    unsafe { ((base + PAGE + 8 * (next + 1)) as *mut u64).write_volatile(target) };
    let stub = base + next * STUB;
    s.block = Some((base, next + 1));
    s.by_target
        .get_or_insert_with(HashMap::new)
        .insert(target, stub);
    stub
}
