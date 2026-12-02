//! JNI functions that take an arm64 `va_list`: `NewObjectV`,
//! `Call<Type>MethodV`, `CallNonvirtual<Type>MethodV` and
//! `CallStatic<Type>MethodV`. C++ code reaches them for every
//! `env->Call...Method(...)` (jni.h's C++ wrappers are variadic functions
//! that pass their `va_list` on). The host's implementations would read an
//! x86_64 `va_list`; instead the call goes to the matching `...A` function
//! with a `jvalue` array, read from the guest's list by the method's
//! parameter types.
//!
//! The functions are recognized by address: the first call to a host
//! function whose first argument is a `JNIEnv*` whose table holds that
//! address at a `V` index. Parameter types come from reflection
//! (`ToReflectedMethod`, `getParameterTypes`), once per method ID.

use std::collections::HashMap;
use std::sync::{Mutex, RwLock};

use crate::asm;
use crate::cpu::{Cpu, call_host_ints};
use crate::ffi::XlCallRegs;
use crate::vararg::ArmList;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// (env, obj, mid, ap)
    Virtual,
    /// (env, obj, cls, mid, ap)
    Nonvirtual,
    /// (env, cls, mid, ap); also NewObjectV
    Static,
}

/// The `V` functions: index and kind; the `A` function follows each.
fn v_index(i: usize) -> Option<Kind> {
    match i {
        29 => Some(Kind::Static),
        34..=63 if (i - 34) % 3 == 1 => Some(Kind::Virtual),
        64..=93 if (i - 64) % 3 == 1 => Some(Kind::Nonvirtual),
        114..=143 if (i - 114) % 3 == 1 => Some(Kind::Static),
        _ => None,
    }
}

/// The variadic functions (`NewObject`, `Call<Type>Method` and the
/// nonvirtual and static variants); the `A` function is two after each.
fn variadic_index(i: usize) -> Option<Kind> {
    match i {
        28 => Some(Kind::Static),
        34..=63 if (i - 34).is_multiple_of(3) => Some(Kind::Virtual),
        64..=93 if (i - 64).is_multiple_of(3) => Some(Kind::Nonvirtual),
        114..=143 if (i - 114).is_multiple_of(3) => Some(Kind::Static),
        _ => None,
    }
}

/// Host addresses seen as call targets: their `V` index, or None.
static KNOWN: RwLock<Option<HashMap<u64, Option<usize>>>> = RwLock::new(None);
/// Parameter types (JNI shorty letters, without the return) per method ID.
static SHORTIES: Mutex<Option<HashMap<u64, Vec<u8>>>> = Mutex::new(None);

fn load64(addr: u64) -> Option<u64> {
    let mut b = [0u8; 8];
    asm::load(addr, &mut b).then(|| u64::from_ne_bytes(b))
}

/// The `V` index of host function `f` called with first argument `x0`.
fn classify(f: u64, x0: u64) -> Option<usize> {
    let table = load64(x0)?;
    // JNINativeInterface begins with four reserved null slots.
    for i in 0..4 {
        if load64(table + i * 8)? != 0 {
            return None;
        }
    }
    (29..=143)
        .filter(|&i| v_index(i).is_some() || variadic_index(i).is_some())
        .chain([REGISTER_NATIVES])
        .find(|&i| load64(table + i as u64 * 8) == Some(f))
}

/// The JNI function index of host function `f` called with first argument
/// `x0`, if it is one the translator converts.
pub fn index(f: u64, x0: u64) -> Option<usize> {
    let known = KNOWN
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&f).copied());
    match known {
        Some(v) => v,
        None => {
            let v = classify(f, x0);
            KNOWN
                .write()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(HashMap::new)
                .insert(f, v);
            v
        }
    }
}

/// Runs the conversion of JNI function `idx` (from `index`); false when
/// the table is not a VM's and the generic mapping applies.
pub fn run_index(cpu: &mut Cpu, f: u64, idx: usize, c: &XlCallRegs) -> bool {
    if idx == REGISTER_NATIVES {
        register_natives(cpu, f, c);
        return true;
    }
    // A variadic call's arguments are read from the guest's registers and
    // stack as an AAPCS64 va_list would read them (exact for any mix of
    // integer and floating-point arguments); a V call's from its list.
    let (kind, variadic) = match (v_index(idx), variadic_index(idx)) {
        (Some(k), _) => (k, false),
        (None, Some(k)) => (k, true),
        (None, None) => return false,
    };
    // A table without the A functions or reflection (not a VM's) is left to
    // the generic mapping.
    let table = load64(c.x[0]).unwrap_or(0);
    let a_idx = if variadic { idx + 2 } else { idx + 1 };
    let a_fn = load64(table + a_idx as u64 * 8).unwrap_or(0);
    if a_fn == 0 || load64(table + TO_REFLECTED_METHOD as u64 * 8).unwrap_or(0) == 0 {
        return false;
    }
    let env = c.x[0];
    let (mid_arg, ap_arg) = if kind == Kind::Nonvirtual {
        (3, 4)
    } else {
        (2, 3)
    };
    let mid = c.x[mid_arg];
    let cls = match kind {
        Kind::Static => c.x[1],
        Kind::Nonvirtual => c.x[2],
        Kind::Virtual => jni(env, GET_OBJECT_CLASS, &[c.x[1]]),
    };
    let constructor = idx == 28 || idx == 29;
    let types = shorty(env, cls, mid, kind == Kind::Static && !constructor);
    if kind == Kind::Virtual && cls != 0 {
        jni(env, DELETE_LOCAL_REF, &[cls]);
    }
    let mut l = if variadic {
        ArmList::from_regs(c, ap_arg)
    } else {
        ArmList::read(c.x[ap_arg])
    };
    let mut vals: Vec<u64> = types
        .iter()
        .map(|t| match t {
            b'F' => u64::from((f64::from_bits(l.next_double()) as f32).to_bits()),
            b'D' => l.next_double(),
            _ => l.next_int(),
        })
        .collect();
    vals.push(0);
    let mut cc = *c;
    cc.x[ap_arg] = vals.as_ptr() as u64;
    let r = cpu.call_host_with(a_fn, &cc);
    cpu.set_return(&r, c.lr);
    true
}

/// `RegisterNatives(env, cls, methods, n)` from guest code: registers entry
/// stubs instead of the guest addresses, so that the VM's calls of the
/// natives do not take the execute fault.
fn register_natives(cpu: &mut Cpu, f: u64, c: &XlCallRegs) {
    let n = (c.x[3] as i32).clamp(0, 1 << 16) as usize;
    let mut methods = vec![[0u64; 3]; n];
    for (i, m) in methods.iter_mut().enumerate() {
        // SAFETY: the guest passes `n` JNINativeMethod entries (three words).
        *m = unsafe { ((c.x[2] + i as u64 * 24) as *const [u64; 3]).read_unaligned() };
        m[2] = crate::stubs::entry_stub(m[2]);
    }
    let mut cc = *c;
    cc.x[2] = methods.as_ptr() as u64;
    let r = cpu.call_host_with(f, &cc);
    cpu.set_return(&r, c.lr);
}

const REGISTER_NATIVES: usize = 215;
const DELETE_LOCAL_REF: usize = 23;
const GET_OBJECT_CLASS: usize = 31;
const GET_METHOD_ID: usize = 33;
const CALL_OBJECT_METHOD_A: usize = 36;
const TO_REFLECTED_METHOD: usize = 9;
const GET_STRING_UTF_CHARS: usize = 169;
const RELEASE_STRING_UTF_CHARS: usize = 170;
const GET_ARRAY_LENGTH: usize = 171;
const GET_OBJECT_ARRAY_ELEMENT: usize = 173;
const EXCEPTION_CHECK: usize = 228;
const EXCEPTION_CLEAR: usize = 17;

/// Calls JNI function `idx` of `env` with `args` after the env.
fn jni(env: u64, idx: usize, args: &[u64]) -> u64 {
    let Some(f) = load64(env)
        .and_then(|t| load64(t + idx as u64 * 8))
        .filter(|&f| f != 0)
    else {
        return 0;
    };
    let mut a = vec![env];
    a.extend_from_slice(args);
    call_host_ints(f, &a)
}

/// The parameter types of method `mid` of `cls`, as shorty letters.
fn shorty(env: u64, cls: u64, mid: u64, is_static: bool) -> Vec<u8> {
    if let Some(s) = SHORTIES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&mid).cloned())
    {
        return s;
    }
    let s = reflect(env, cls, mid, is_static);
    SHORTIES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(mid, s.clone());
    s
}

fn reflect(env: u64, cls: u64, mid: u64, is_static: bool) -> Vec<u8> {
    let none = [0u64; 1];
    let mut out = Vec::new();
    let m = jni(env, TO_REFLECTED_METHOD, &[cls, mid, u64::from(is_static)]);
    if m == 0 {
        jni(env, EXCEPTION_CLEAR, &[]);
        return out;
    }
    let mcls = jni(env, GET_OBJECT_CLASS, &[m]);
    let gpt = jni(
        env,
        GET_METHOD_ID,
        &[
            mcls,
            c"getParameterTypes".as_ptr() as u64,
            c"()[Ljava/lang/Class;".as_ptr() as u64,
        ],
    );
    let arr = if gpt != 0 {
        jni(env, CALL_OBJECT_METHOD_A, &[m, gpt, none.as_ptr() as u64])
    } else {
        0
    };
    if arr != 0 {
        let n = jni(env, GET_ARRAY_LENGTH, &[arr]) as u32;
        for i in 0..n {
            let c = jni(env, GET_OBJECT_ARRAY_ELEMENT, &[arr, u64::from(i)]);
            let ccls = jni(env, GET_OBJECT_CLASS, &[c]);
            let gn = jni(
                env,
                GET_METHOD_ID,
                &[
                    ccls,
                    c"getName".as_ptr() as u64,
                    c"()Ljava/lang/String;".as_ptr() as u64,
                ],
            );
            let name = jni(env, CALL_OBJECT_METHOD_A, &[c, gn, none.as_ptr() as u64]);
            let chars = jni(env, GET_STRING_UTF_CHARS, &[name, 0]);
            let letter = if chars == 0 {
                b'L'
            } else {
                // SAFETY: GetStringUTFChars returns a NUL-terminated string.
                let s = unsafe { core::ffi::CStr::from_ptr(chars as *const core::ffi::c_char) };
                let l = match s.to_bytes() {
                    b"int" => b'I',
                    b"long" => b'J',
                    b"float" => b'F',
                    b"double" => b'D',
                    b"boolean" => b'Z',
                    b"byte" => b'B',
                    b"char" => b'C',
                    b"short" => b'S',
                    _ => b'L',
                };
                jni(env, RELEASE_STRING_UTF_CHARS, &[name, chars]);
                l
            };
            out.push(letter);
            for r in [name, ccls, c] {
                if r != 0 {
                    jni(env, DELETE_LOCAL_REF, &[r]);
                }
            }
        }
        jni(env, DELETE_LOCAL_REF, &[arr]);
    }
    for r in [mcls, m] {
        if r != 0 {
            jni(env, DELETE_LOCAL_REF, &[r]);
        }
    }
    if jni(env, EXCEPTION_CHECK, &[]) & 0xff != 0 {
        jni(env, EXCEPTION_CLEAR, &[]);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn v_indices() {
        use super::{Kind, v_index};
        assert_eq!(v_index(29), Some(Kind::Static)); // NewObjectV
        assert_eq!(v_index(35), Some(Kind::Virtual)); // CallObjectMethodV
        assert_eq!(v_index(62), Some(Kind::Virtual)); // CallVoidMethodV
        assert_eq!(v_index(65), Some(Kind::Nonvirtual)); // CallNonvirtualObjectMethodV
        assert_eq!(v_index(115), Some(Kind::Static)); // CallStaticObjectMethodV
        assert_eq!(v_index(130), Some(Kind::Static)); // CallStaticIntMethodV
        assert_eq!(v_index(142), Some(Kind::Static)); // CallStaticVoidMethodV
        assert_eq!(v_index(129), None);
        assert_eq!(v_index(36), None);
        use super::variadic_index;
        assert_eq!(variadic_index(28), Some(Kind::Static)); // NewObject
        assert_eq!(variadic_index(61), Some(Kind::Virtual)); // CallVoidMethod
        assert_eq!(variadic_index(91), Some(Kind::Nonvirtual)); // CallNonvirtualVoidMethod
        assert_eq!(variadic_index(129), Some(Kind::Static)); // CallStaticIntMethod
        assert_eq!(variadic_index(130), None);
    }
}
