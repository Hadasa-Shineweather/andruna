//! Pagefile-backed sections for lx's shared memory objects (`memfd`,
//! ashmem, shared anonymous mappings; [`crate::shm`]).
//!
//! A section of the paging file has a fixed size, given at creation. Its
//! pages are shared by every view in every process that holds a handle,
//! which is what makes the objects coherent across processes once a
//! handle is duplicated into another one (binder does that).

use core::ffi::c_void;

use windows::Win32::Foundation::{
    DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, INVALID_HANDLE_VALUE,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP, FILE_MAP_READ, FILE_MAP_WRITE, MEMORY_BASIC_INFORMATION,
    MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_EXECUTE_READWRITE, SECTION_MAP_READ,
    SECTION_QUERY, UnmapViewOfFile, VirtualQuery,
};
use windows::Win32::System::Threading::GetCurrentProcess;

use super::OwnedHandle;
use crate::errno::{Errno, SysResult};

/// The Windows allocation granularity: views start on multiples of it.
const GRANULARITY: u64 = 64 << 10;

/// A new pagefile-backed section of `size` bytes (more than 0), mappable
/// for reading, writing and execution.
pub fn create(size: u64) -> SysResult<OwnedHandle> {
    // SAFETY: an unnamed section of the paging file with default
    // security; the handle is owned by the result.
    let h = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            None,
            PAGE_EXECUTE_READWRITE,
            (size >> 32) as u32,
            size as u32,
            None,
        )
    }
    .map_err(|e| match Errno::from(e) {
        // The commit limit: Linux reports ENOSPC when tmpfs is full.
        Errno::ENOMEM => Errno::ENOSPC,
        e => e,
    })?;
    Ok(OwnedHandle::from_raw(h))
}

/// A second handle to the section `h` in this process: with the same
/// access, or (`read_only`) only for mapping it for reading.
pub fn duplicate(h: HANDLE, read_only: bool) -> SysResult<OwnedHandle> {
    let mut out = HANDLE::default();
    let (access, opts) = if read_only {
        (SECTION_MAP_READ.0 | SECTION_QUERY.0, Default::default())
    } else {
        (0, DUPLICATE_SAME_ACCESS)
    };
    // SAFETY: duplicates a live handle within this process into `out`.
    unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            h,
            GetCurrentProcess(),
            &mut out,
            access,
            false,
            opts,
        )
    }
    .map_err(Errno::from)?;
    Ok(OwnedHandle::from_raw(out))
}

/// A view of `[off, off+len)` of a section, unmapped on drop.
struct View {
    base: *mut c_void,
    /// Bytes from the view's base to `off`.
    delta: usize,
}

impl View {
    fn new(h: HANDLE, access: FILE_MAP, off: u64, len: usize) -> SysResult<Self> {
        let start = off - off % GRANULARITY;
        let delta = (off - start) as usize;
        // SAFETY: maps a view of a live section; Windows checks the range.
        let v =
            unsafe { MapViewOfFile(h, access, (start >> 32) as u32, start as u32, delta + len) };
        if v.Value.is_null() {
            return Err(Errno::from(windows::core::Error::from_thread()));
        }
        Ok(Self {
            base: v.Value,
            delta,
        })
    }

    fn at(&self) -> *mut u8 {
        // SAFETY: inside the view (`delta` is below its size).
        unsafe { (self.base as *mut u8).add(self.delta) }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: the view this value mapped; nothing refers to it after.
        let _ = unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.base }) };
    }
}

/// Copies `out.len()` bytes of the section from `off`.
pub fn read(h: HANDLE, off: u64, out: &mut [u8]) -> SysResult<()> {
    if out.is_empty() {
        return Ok(());
    }
    let v = View::new(h, FILE_MAP_READ, off, out.len())?;
    // SAFETY: the view covers `out.len()` bytes at `v.at()`; `out` is a
    // separate Rust buffer.
    unsafe { core::ptr::copy_nonoverlapping(v.at(), out.as_mut_ptr(), out.len()) };
    Ok(())
}

/// Copies `data` into the section at `off`.
pub fn write(h: HANDLE, off: u64, data: &[u8]) -> SysResult<()> {
    if data.is_empty() {
        return Ok(());
    }
    let v = View::new(h, FILE_MAP_WRITE, off, data.len())?;
    // SAFETY: as in `read`, written instead.
    unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), v.at(), data.len()) };
    Ok(())
}

/// Copies `len` bytes of the section `from` at 0 to `to` at 0.
pub fn copy(from: HANDLE, to: HANDLE, len: u64) -> SysResult<()> {
    if len == 0 {
        return Ok(());
    }
    let len = usize::try_from(len).map_err(|_| Errno::ENOMEM)?;
    let a = View::new(from, FILE_MAP_READ, 0, len)?;
    let b = View::new(to, FILE_MAP_WRITE, 0, len)?;
    // SAFETY: two distinct views of `len` bytes each.
    unsafe { core::ptr::copy_nonoverlapping(a.at(), b.at(), len) };
    Ok(())
}

/// Whether the section `h` can be mapped for writing with this handle.
pub fn writable(h: HANDLE) -> bool {
    View::new(h, FILE_MAP_WRITE, 0, 0).is_ok()
}

/// The size of a section a handle refers to (rounded up to pages), or
/// `None` when the handle is not a section that can be mapped for reading.
pub fn size_of_section(h: HANDLE) -> Option<u64> {
    // A view of the whole section.
    let v = View::new(h, FILE_MAP_READ, 0, 0).ok()?;
    let mut mbi = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: queries the view just mapped into a valid out buffer.
    let n = unsafe {
        VirtualQuery(
            Some(v.base),
            &mut mbi,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    (n != 0).then_some(mbi.RegionSize as u64)
}
