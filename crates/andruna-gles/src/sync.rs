//! `EGL_KHR_fence_sync` and `EGL_KHR_wait_sync` on Direct3D 11 event
//! queries (ADR 0072).
//!
//! ANGLE's Direct3D 11 back end does not offer EGL fence syncs, and HWUI
//! needs them (its hardware bitmap uploader waits on one, its release fences
//! fall back to them without `EGL_ANDROID_native_fence_sync`, ADR 0062). A
//! fence is a `D3D11_QUERY_EVENT` ended on ANGLE's immediate context after
//! the current context's commands: ANGLE issues its Direct3D calls as GL
//! calls are made, so the query completes when the GPU has executed every
//! command before the fence. `eglClientWaitSync` polls the query (flushing
//! first when asked); `eglWaitSync` returns at once, because every context
//! of the display shares the one immediate context, which executes in
//! order.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_ASYNC_GETDATA_DONOTFLUSH, D3D11_QUERY_DESC, D3D11_QUERY_EVENT, ID3D11DeviceContext,
    ID3D11Query,
};

use crate::egl::{self, EGL_FALSE, EGL_TRUE};

const EGL_SYNC_FENCE_KHR: i32 = 0x30F9;
const EGL_SYNC_TYPE_KHR: i32 = 0x30F7;
const EGL_SYNC_STATUS_KHR: i32 = 0x30F1;
const EGL_SYNC_CONDITION_KHR: i32 = 0x30F8;
const EGL_SIGNALED_KHR: i32 = 0x30F2;
const EGL_UNSIGNALED_KHR: i32 = 0x30F3;
const EGL_SYNC_PRIOR_COMMANDS_COMPLETE_KHR: i32 = 0x30F0;
const EGL_SYNC_FLUSH_COMMANDS_BIT_KHR: i32 = 0x0001;
const EGL_TIMEOUT_EXPIRED_KHR: i32 = 0x30F5;
const EGL_CONDITION_SATISFIED_KHR: i32 = 0x30F6;
const EGL_FOREVER_KHR: u64 = u64::MAX;
const EGL_NONE: i64 = 0x3038;

/// A fence: the query and the context it was ended on.
struct Fence {
    dpy: usize,
    ctx: ID3D11DeviceContext,
    query: ID3D11Query,
}

// SAFETY: the device has multithread protection on (buffer.rs, window.rs),
// so its immediate context may be used from any thread.
unsafe impl Send for Fence {}

static LIVE: Mutex<Option<HashSet<usize>>> = Mutex::new(None);

fn live() -> std::sync::MutexGuard<'static, Option<HashSet<usize>>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn fence(s: usize) -> Option<&'static Fence> {
    if live().as_ref().is_some_and(|l| l.contains(&s)) {
        // SAFETY: a live fence made by `create`.
        Some(unsafe { &*(s as *const Fence) })
    } else {
        None
    }
}

fn signaled(f: &Fence, flush: bool) -> bool {
    let flags = if flush {
        0
    } else {
        D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32
    };
    // An event query writes TRUE once the GPU reached it (S_FALSE, which is
    // a success code, leaves the data alone until then).
    let mut done: i32 = 0;
    // SAFETY: COM call on a live query with a BOOL-sized buffer.
    let r = unsafe {
        f.ctx.GetData(
            &f.query,
            Some(&mut done as *mut i32 as *mut std::ffi::c_void),
            size_of::<i32>() as u32,
            flags,
        )
    };
    r.is_ok() && done != 0
}

fn create(dpy: usize, ty: i32, attribs: Vec<(i64, i64)>) -> Result<usize, egl::EglError> {
    if ty != EGL_SYNC_FENCE_KHR {
        return Err(egl::EglError::BadAttribute);
    }
    if attribs.iter().any(|(k, _)| *k != EGL_NONE) {
        return Err(egl::EglError::BadAttribute);
    }
    let cur = egl::Current::get();
    if cur.ctx == 0 || cur.dpy != dpy {
        return Err(egl::EglError::BadMatch);
    }
    let device = egl::d3d11_device(dpy).ok_or(egl::EglError::BadDisplay)?;
    egl::flush();
    let desc = D3D11_QUERY_DESC {
        Query: D3D11_QUERY_EVENT,
        MiscFlags: 0,
    };
    let mut q = None;
    // SAFETY: COM calls on ANGLE's device and its immediate context.
    let (ctx, query) = unsafe {
        device
            .CreateQuery(&desc, Some(&mut q))
            .map_err(|_| egl::EglError::BadAlloc)?;
        let ctx = device
            .GetImmediateContext()
            .map_err(|_| egl::EglError::BadAlloc)?;
        let query = q.ok_or(egl::EglError::BadAlloc)?;
        ctx.End(&query);
        (ctx, query)
    };
    let p = Box::into_raw(Box::new(Fence { dpy, ctx, query })) as usize;
    live().get_or_insert_with(HashSet::new).insert(p);
    Ok(p)
}

fn destroy(dpy: usize, s: usize) -> bool {
    let mut g = live();
    let Some(l) = g.as_mut() else { return false };
    if !l.contains(&s) {
        return false;
    }
    // SAFETY: a live fence made by `create`.
    if unsafe { &*(s as *const Fence) }.dpy != dpy {
        return false;
    }
    l.remove(&s);
    drop(g);
    // SAFETY: the last reference of a fence made by `create`.
    drop(unsafe { Box::from_raw(s as *mut Fence) });
    true
}

fn client_wait(f: &Fence, flags: i32, timeout_ns: u64) -> i32 {
    let flush = flags & EGL_SYNC_FLUSH_COMMANDS_BIT_KHR != 0;
    if signaled(f, flush) {
        return EGL_CONDITION_SATISFIED_KHR;
    }
    if timeout_ns == 0 {
        return EGL_TIMEOUT_EXPIRED_KHR;
    }
    let deadline =
        (timeout_ns != EGL_FOREVER_KHR).then(|| Instant::now() + Duration::from_nanos(timeout_ns));
    loop {
        // The first check flushed if asked; the GPU is working.
        std::thread::yield_now();
        if signaled(f, false) {
            return EGL_CONDITION_SATISFIED_KHR;
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return EGL_TIMEOUT_EXPIRED_KHR;
        }
    }
}

fn attrib(f: &Fence, attr: i32) -> Option<i64> {
    Some(match attr {
        EGL_SYNC_TYPE_KHR => i64::from(EGL_SYNC_FENCE_KHR),
        EGL_SYNC_STATUS_KHR => i64::from(if signaled(f, false) {
            EGL_SIGNALED_KHR
        } else {
            EGL_UNSIGNALED_KHR
        }),
        EGL_SYNC_CONDITION_KHR => i64::from(EGL_SYNC_PRIOR_COMMANDS_COMPLETE_KHR),
        _ => return None,
    })
}

/// Reads an `EGL_NONE`-terminated list of `T` pairs (null is empty).
///
/// # Safety
///
/// `p` is null or a terminated attribute list.
unsafe fn list<T: Copy + Into<i64>>(p: usize) -> Vec<(i64, i64)> {
    let mut v = Vec::new();
    if p == 0 {
        return v;
    }
    let p = p as *const T;
    let mut i = 0;
    loop {
        // SAFETY: inside the caller's terminated list (contract).
        let k: i64 = unsafe { p.add(i).read_unaligned() }.into();
        if k == EGL_NONE || i > 64 {
            break;
        }
        // SAFETY: as above.
        let val: i64 = unsafe { p.add(i + 1).read_unaligned() }.into();
        v.push((k, val));
        i += 2;
    }
    v
}

fn result(r: Result<usize, egl::EglError>) -> usize {
    match r {
        Ok(s) => s,
        Err(e) => {
            egl::raise(e);
            0
        }
    }
}

gfn! {
    unsafe fn create_sync_khr(dpy: usize, ty: i32, attribs: usize) -> usize {
        crate::guard(0, || {
            egl::enter();
            // SAFETY: the guest's EGLint list (EGL contract).
            result(create(dpy, ty, unsafe { list::<i32>(attribs) }))
        })
    }
}

gfn! {
    unsafe fn create_sync(dpy: usize, ty: i32, attribs: usize) -> usize {
        crate::guard(0, || {
            egl::enter();
            // SAFETY: the guest's EGLAttrib list (EGL 1.5 contract).
            result(create(dpy, ty, unsafe { list::<i64>(attribs) }))
        })
    }
}

gfn! {
    unsafe fn destroy_sync(dpy: usize, s: usize) -> u32 {
        crate::guard(EGL_FALSE, || {
            egl::enter();
            if destroy(dpy, s) {
                EGL_TRUE
            } else {
                egl::raise(egl::EglError::BadParameter);
                EGL_FALSE
            }
        })
    }
}

gfn! {
    unsafe fn client_wait_sync(_dpy: usize, s: usize, flags: i32, timeout: u64) -> i32 {
        crate::guard(EGL_FALSE as i32, || {
            egl::enter();
            match fence(s) {
                Some(f) => client_wait(f, flags, timeout),
                None => {
                    egl::raise(egl::EglError::BadParameter);
                    EGL_FALSE as i32
                }
            }
        })
    }
}

gfn! {
    unsafe fn wait_sync(_dpy: usize, s: usize, flags: i32) -> i32 {
        crate::guard(EGL_FALSE as i32, || {
            egl::enter();
            if fence(s).is_none() || flags != 0 {
                egl::raise(egl::EglError::BadParameter);
                return EGL_FALSE as i32;
            }
            // One immediate context executes in order (module comment).
            EGL_TRUE as i32
        })
    }
}

gfn! {
    unsafe fn get_sync_attrib_khr(_dpy: usize, s: usize, attr: i32, value: *mut i32) -> u32 {
        crate::guard(EGL_FALSE, || {
            egl::enter();
            match fence(s).and_then(|f| attrib(f, attr)) {
                Some(v) if !value.is_null() => {
                    // SAFETY: the guest's EGLint* (EGL contract).
                    unsafe { value.write_unaligned(v as i32) };
                    EGL_TRUE
                }
                _ => {
                    egl::raise(egl::EglError::BadParameter);
                    EGL_FALSE
                }
            }
        })
    }
}

gfn! {
    unsafe fn get_sync_attrib(_dpy: usize, s: usize, attr: i32, value: *mut i64) -> u32 {
        crate::guard(EGL_FALSE, || {
            egl::enter();
            match fence(s).and_then(|f| attrib(f, attr)) {
                Some(v) if !value.is_null() => {
                    // SAFETY: the guest's EGLAttrib* (EGL 1.5 contract).
                    unsafe { value.write_unaligned(v) };
                    EGL_TRUE
                }
                _ => {
                    egl::raise(egl::EglError::BadParameter);
                    EGL_FALSE
                }
            }
        })
    }
}

/// The fence functions implemented here, by name.
pub fn intercepts() -> Vec<(&'static str, usize)> {
    vec![
        ("eglCreateSyncKHR", create_sync_khr as usize),
        ("eglCreateSync", create_sync as usize),
        ("eglDestroySyncKHR", destroy_sync as usize),
        ("eglDestroySync", destroy_sync as usize),
        ("eglClientWaitSyncKHR", client_wait_sync as usize),
        ("eglClientWaitSync", client_wait_sync as usize),
        ("eglWaitSyncKHR", wait_sync as usize),
        ("eglWaitSync", wait_sync as usize),
        ("eglGetSyncAttribKHR", get_sync_attrib_khr as usize),
        ("eglGetSyncAttrib", get_sync_attrib as usize),
    ]
}
