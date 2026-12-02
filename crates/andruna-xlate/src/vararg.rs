//! `va_list` conversion for the host's `printf` family.
//!
//! An arm64 `va_list` is a structure (stack pointer, general and vector
//! register save areas with negative offsets); an x86_64 `va_list` is a
//! different structure. The arguments are taken from the guest's list in
//! the order the format string consumes them and laid out as an x86_64
//! list whose register areas are exhausted, so every argument comes from
//! its overflow area.

use crate::cpu::Cpu;
use crate::ffi::XlCallRegs;
use crate::overrides::host;

/// An AAPCS64 `va_list` being read.
pub(crate) struct ArmList {
    stack: u64,
    gr_top: u64,
    vr_top: u64,
    gr_offs: i32,
    vr_offs: i32,
}

impl ArmList {
    /// The variadic arguments of a call whose first `named` integer
    /// arguments are named: what `va_start` in the callee would give.
    pub(crate) fn from_regs(c: &XlCallRegs, named: usize) -> ArmList {
        ArmList {
            stack: c.sp,
            gr_top: c.x.as_ptr() as u64 + 64,
            vr_top: c.v.as_ptr() as u64 + 128,
            gr_offs: -(((8 - named.min(8)) * 8) as i32),
            vr_offs: -128,
        }
    }

    pub(crate) fn read(p: u64) -> ArmList {
        // SAFETY: the guest passes a pointer to its va_list (32 bytes).
        let w = unsafe { (p as *const [u64; 4]).read_unaligned() };
        ArmList {
            stack: w[0],
            gr_top: w[1],
            vr_top: w[2],
            gr_offs: w[3] as u32 as i32,
            vr_offs: (w[3] >> 32) as u32 as i32,
        }
    }

    pub(crate) fn next_int(&mut self) -> u64 {
        let a = if self.gr_offs < 0 {
            let a = self.gr_top.wrapping_add_signed(i64::from(self.gr_offs));
            self.gr_offs += 8;
            a
        } else {
            let a = self.stack;
            self.stack += 8;
            a
        };
        // SAFETY: a slot of the guest's argument area.
        unsafe { (a as *const u64).read_unaligned() }
    }

    pub(crate) fn next_double(&mut self) -> u64 {
        let a = if self.vr_offs < 0 {
            let a = self.vr_top.wrapping_add_signed(i64::from(self.vr_offs));
            self.vr_offs += 16;
            a
        } else {
            let a = self.stack;
            self.stack += 8;
            a
        };
        // SAFETY: a slot of the guest's argument area.
        unsafe { (a as *const u64).read_unaligned() }
    }

    fn next_quad(&mut self) -> [u64; 2] {
        let a = if self.vr_offs < 0 {
            let a = self.vr_top.wrapping_add_signed(i64::from(self.vr_offs));
            self.vr_offs += 16;
            a
        } else {
            let a = (self.stack + 15) & !15;
            self.stack = a + 16;
            a
        };
        // SAFETY: a 16-byte slot of the guest's argument area.
        unsafe { (a as *const [u64; 2]).read_unaligned() }
    }
}

/// An x86_64 `va_list` with all arguments in its overflow area.
pub struct HostList {
    words: Vec<u64>,
    tag: [u64; 3],
}

impl HostList {
    /// The `va_list` argument for the host call.
    pub fn as_arg(&mut self) -> u64 {
        // gp_offset 48 and fp_offset 176: the register areas are used up.
        self.tag[0] = 48 | (176 << 32);
        self.tag[1] = self.words.as_ptr() as u64;
        self.tag[2] = self.words.as_ptr() as u64;
        self.tag.as_mut_ptr() as u64
    }
}

/// Converts the guest's list `ap` for the format string `fmt`.
pub fn convert(fmt: u64, ap: u64) -> HostList {
    let mut l = ArmList::read(ap);
    let mut words = Vec::new();
    let f = if fmt == 0 {
        &[][..]
    } else {
        // SAFETY: the guest passes a NUL-terminated format string.
        unsafe { core::ffi::CStr::from_ptr(fmt as *const core::ffi::c_char) }.to_bytes()
    };
    let mut i = 0;
    while i < f.len() {
        if f[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        if i < f.len() && f[i] == b'%' {
            i += 1;
            continue;
        }
        // Flags, width, precision.
        while i < f.len() && b"-+ #0'I".contains(&f[i]) {
            i += 1;
        }
        let mut digits_then_dollar = i;
        while digits_then_dollar < f.len() && f[digits_then_dollar].is_ascii_digit() {
            digits_then_dollar += 1;
        }
        if digits_then_dollar < f.len() && f[digits_then_dollar] == b'$' {
            // Positional arguments are not converted; stop here (the
            // remaining arguments are passed in order).
            break;
        }
        if i < f.len() && f[i] == b'*' {
            words.push(l.next_int());
            i += 1;
        }
        while i < f.len() && f[i].is_ascii_digit() {
            i += 1;
        }
        if i < f.len() && f[i] == b'.' {
            i += 1;
            if i < f.len() && f[i] == b'*' {
                words.push(l.next_int());
                i += 1;
            }
            while i < f.len() && f[i].is_ascii_digit() {
                i += 1;
            }
        }
        let mut long_double = false;
        while i < f.len() && b"hlLqjzt".contains(&f[i]) {
            long_double |= f[i] == b'L';
            i += 1;
        }
        if i >= f.len() {
            break;
        }
        match f[i] {
            b'e' | b'E' | b'f' | b'F' | b'g' | b'G' | b'a' | b'A' => {
                if long_double {
                    let q = l.next_quad();
                    if words.len() % 2 == 1 {
                        words.push(0);
                    }
                    words.extend_from_slice(&q);
                } else {
                    words.push(l.next_double());
                }
            }
            b'm' => {}
            _ => words.push(l.next_int()),
        }
        i += 1;
    }
    // Spare words for anything the parser did not see.
    words.extend_from_slice(&[0; 4]);
    HostList { words, tag: [0; 3] }
}

/// Calls host `name` with the format at `fmt_arg` and the list at `ap_arg`
/// converted.
fn call_v(cpu: &mut Cpu, c: &XlCallRegs, name: &str, fmt_arg: usize, ap_arg: usize) {
    let mut l = convert(c.x[fmt_arg], c.x[ap_arg]);
    let mut cc = *c;
    cc.x[ap_arg] = l.as_arg();
    let r = cpu.call_host_with(host(name), &cc);
    cpu.set_return(&r, c.lr);
}

pub fn vsnprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "vsnprintf", 2, 3);
}
pub fn vsprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "vsprintf", 1, 2);
}
pub fn vfprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "vfprintf", 1, 2);
}
pub fn vprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "vprintf", 0, 1);
}
pub fn vdprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "vdprintf", 1, 2);
}
pub fn vasprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "vasprintf", 1, 2);
}
pub fn vsnprintf_chk(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "__vsnprintf_chk", 4, 5);
}
pub fn vsprintf_chk(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "__vsprintf_chk", 3, 4);
}
pub fn android_log_vprint(cpu: &mut Cpu, c: &XlCallRegs) {
    call_v(cpu, c, "__android_log_vprint", 2, 3);
}

// ---- the variadic printf family: the guest's arguments as a list ----------

/// Calls host `vname` (the `va_list` variant of a variadic function) for a
/// guest call whose format string is argument `fmt_arg`: the variadic
/// arguments are read from the guest's registers and stack as an AAPCS64
/// `va_list` would and converted.
fn call_fmt(cpu: &mut Cpu, c: &XlCallRegs, vname: &str, fmt_arg: usize) {
    let named = fmt_arg + 1;
    let gr = c.x;
    let vr = c.v;
    let gr_offs = -(((8 - named) * 8) as i32);
    let vr_offs = -128i32;
    let list: [u64; 4] = [
        c.sp,
        gr.as_ptr() as u64 + 64,
        vr.as_ptr() as u64 + 128,
        u64::from(gr_offs as u32) | (u64::from(vr_offs as u32) << 32),
    ];
    let mut l = convert(c.x[fmt_arg], list.as_ptr() as u64);
    let mut cc = *c;
    cc.x[named] = l.as_arg();
    let r = cpu.call_host_with(host(vname), &cc);
    cpu.set_return(&r, c.lr);
}

pub fn printf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "vprintf", 0);
}
pub fn fprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "vfprintf", 1);
}
pub fn sprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "vsprintf", 1);
}
pub fn snprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "vsnprintf", 2);
}
pub fn dprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "vdprintf", 1);
}
pub fn asprintf(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "vasprintf", 1);
}
pub fn syslog(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "vsyslog", 1);
}
pub fn snprintf_chk(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "__vsnprintf_chk", 4);
}
pub fn sprintf_chk(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "__vsprintf_chk", 3);
}
pub fn android_log_print(cpu: &mut Cpu, c: &XlCallRegs) {
    call_fmt(cpu, c, "__android_log_vprint", 2);
}
