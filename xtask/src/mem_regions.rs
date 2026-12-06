//! `cargo xtask mem-regions`: where a process's memory goes, page by page
//! (docs/plan/memory-baseline.md).
//!
//! Walks the process's committed regions (`VirtualQueryEx`), asks Windows
//! for every committed page whether it is in the working set and whether
//! it is shareable and shared (`QueryWorkingSetEx`), names mapped and image
//! regions by their file (`GetMappedFileNameW`) and the stacks of the
//! process's Windows threads (from their TEBs), and, given the guest's
//! `/proc/self/maps` as lx reports it (`--guest-maps`, written by
//! andruna-app with `ANDRUNA_MEMORY_MAPS` set), attributes guest pages to
//! the guest mapping they belong to: its file or its name (`dalvik-main
//! space`, `scudo:primary`, `stack_and_tls:...`).
//!
//! Writes one CSV row per piece of a Windows region that lies in one guest
//! mapping, and a summary by category. Only reads the process; it may be
//! run on any process the user can open.
//!
//! The parsing and classification are plain code (tested everywhere); the
//! walk is Windows only.

#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use crate::util::{Error, Result};

pub struct Options {
    pub pid: u32,
    pub guest_maps: Option<PathBuf>,
    pub out: Option<PathBuf>,
}

/// One line of lx's `/proc/self/maps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuestMap {
    pub start: usize,
    pub end: usize,
    pub perms: String,
    pub name: String,
}

/// Parses `/proc/self/maps` text; lines that do not parse are skipped.
pub fn parse_maps(text: &str) -> Vec<GuestMap> {
    let mut v: Vec<GuestMap> = text
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let range = it.next()?;
            let perms = it.next()?.to_string();
            let _off = it.next()?;
            let _dev = it.next()?;
            let _inode = it.next()?;
            let name = it.collect::<Vec<_>>().join(" ");
            let (a, b) = range.split_once('-')?;
            Some(GuestMap {
                start: usize::from_str_radix(a, 16).ok()?,
                end: usize::from_str_radix(b, 16).ok()?,
                perms,
                name,
            })
        })
        .collect();
    v.sort_by_key(|m| m.start);
    v
}

/// The Windows type of a region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WinType {
    Image,
    Mapped,
    Private,
}

impl WinType {
    pub fn name(self) -> &'static str {
        match self {
            WinType::Image => "image",
            WinType::Mapped => "mapped",
            WinType::Private => "private",
        }
    }
}

/// The last path component of a guest or Windows path.
fn base_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

/// The category a piece of memory belongs to, from the guest mapping's
/// name (when the piece is a guest page), the Windows region's type and
/// its file. Categories are the rows of the baseline's table.
pub fn categorize(
    guest: Option<&GuestMap>,
    win: WinType,
    win_file: &str,
    host_stack: bool,
) -> String {
    let wf = win_file.to_ascii_lowercase();
    let Some(g) = guest else {
        if host_stack {
            return "host thread stacks".into();
        }
        return match win {
            WinType::Image => {
                let b = base_name(&wf);
                let graphics = [
                    "libglesv2",
                    "libegl",
                    "d3d",
                    "dxgi",
                    "igd",
                    "igc",
                    "intelcontrol",
                    "nvwgf",
                    "nvd3d",
                    "atidx",
                    "amdxx",
                    "dcomp",
                    "dxcore",
                ];
                if graphics.iter().any(|g| b.starts_with(g)) {
                    "host DLLs: ANGLE and graphics driver".into()
                } else if b.starts_with("andruna") {
                    "host executable (andruna-app)".into()
                } else {
                    "host DLLs: Windows and others".into()
                }
            }
            WinType::Mapped if is_boot_image(&wf) => "boot image (.art, .oat)".into(),
            WinType::Mapped if wf.is_empty() => "host mapped: anonymous sections".into(),
            WinType::Mapped => format!("host mapped: {}", base_name(&wf)),
            WinType::Private => "host private (Rust and Windows heaps, driver allocations)".into(),
        };
    };
    let n = g.name.as_str();
    let ln = n.to_ascii_lowercase();
    // A segment the linker filled into anonymous memory (andruna-app's
    // dump names it `[elf]<path>`).
    let ln = ln.strip_prefix("[elf]").map(String::from).unwrap_or(ln);
    if n.is_empty() {
        if win == WinType::Mapped && is_boot_image(&wf) {
            return "boot image (.art, .oat)".into();
        }
        return "guest anonymous, unnamed".into();
    }
    if is_boot_image(&ln) {
        return "boot image (.art, .oat)".into();
    }
    if ln.starts_with("[anon:dalvik-") || ln.starts_with("dalvik-") {
        let d = ln
            .trim_start_matches("[anon:")
            .trim_start_matches("dalvik-");
        if d.contains("jit") || d.contains("code cache") || d.contains("data cache") {
            return "JIT code and data cache".into();
        }
        if d.starts_with("main space")
            || d.starts_with("region space")
            || d.starts_with("non moving space")
            || d.starts_with("zygote space")
            || d.starts_with("large object")
            || d.starts_with("allocation space")
            || d.starts_with("free list large object")
            || d.contains("concurrent mark compact")
        {
            return "Java heap (spaces)".into();
        }
        if d.contains("linearalloc") || d.contains("linear alloc") {
            return "ART LinearAlloc (class metadata)".into();
        }
        return "ART runtime structures (bitmaps, card table, tables)".into();
    }
    if ln.contains("stack_and_tls")
        || ln.contains("thread signal stack")
        || ln.contains("[stack")
        || ln.contains("pthread")
    {
        return "guest thread stacks".into();
    }
    if ln.contains("linker_alloc") || ln.contains("linker") && !ln.ends_with(".so") {
        return "guest linker allocations".into();
    }
    if ln.contains("scudo") || ln.contains("jemalloc") || ln.contains("libc_malloc") {
        return "malloc arenas (scudo)".into();
    }
    if ln.contains("binder") {
        return "binder buffers".into();
    }
    if ln.contains("/fonts/")
        || ln.ends_with(".ttf")
        || ln.ends_with(".otf")
        || ln.ends_with(".ttc")
    {
        return "fonts".into();
    }
    if ln.contains("icudt") || ln.contains("/icu/") {
        return "ICU data".into();
    }
    if ln.ends_with(".so") || ln.contains(".so ") {
        let b = base_name(&ln);
        let what = if g.perms.contains('x') {
            "text"
        } else if g.perms.contains('w') {
            "data"
        } else {
            "read-only and relro"
        };
        let lib = if b == "libart.so" || b.starts_with("libart") || b.starts_with("libdex") {
            "libart and ART libraries"
        } else if b.starts_with("libhwui")
            || b.starts_with("libskia")
            || b.starts_with("libgui")
            || b.starts_with("libui")
            || b.starts_with("libgles")
            || b.starts_with("libegl")
            || b.starts_with("libandruna")
        {
            "graphics libraries"
        } else {
            "other libraries"
        };
        return format!(".so {what}: {lib}");
    }
    if ln.starts_with("/data/app") || ln.starts_with("/data/data") || ln.contains("/oat/") {
        if ln.ends_with(".odex")
            || ln.ends_with(".vdex")
            || ln.ends_with(".art")
            || ln.ends_with(".oat")
        {
            return "app odex, vdex, art".into();
        }
        if ln.ends_with(".apk") {
            return "app APK (resources, dex)".into();
        }
        return "app files".into();
    }
    if ln.ends_with(".odex")
        || ln.ends_with(".vdex")
        || ln.ends_with(".oat")
        || ln.ends_with(".art")
    {
        return "framework odex, vdex, art (not boot)".into();
    }
    if ln.ends_with(".jar") || ln.ends_with(".apk") {
        return "framework jars and APKs (resources, dex)".into();
    }
    if ln.starts_with("/dev/ashmem") || ln.contains("memfd:") || ln.starts_with("/dev/andruna") {
        return "shared memory (ashmem, memfd, graphics buffers)".into();
    }
    if ln.starts_with('/') {
        return format!("other files: {}", base_name(&ln));
    }
    format!(
        "guest named: {}",
        n.trim_start_matches("[anon:").trim_end_matches(']')
    )
}

/// Boot image files: `boot*.art`, `boot*.oat`, `boot*.vdex` and the region
/// sysd maps them in.
fn is_boot_image(lower: &str) -> bool {
    let b = base_name(lower);
    (b.starts_with("boot") && (b.ends_with(".art") || b.ends_with(".oat") || b.ends_with(".vdex")))
        || b.contains("boot-image")
        || b.contains("bootimage")
}

/// Counters of one row or category, in pages.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pages {
    pub committed: u64,
    pub ws: u64,
    pub ws_private: u64,
    pub ws_shareable: u64,
    pub ws_shared: u64,
}

impl Pages {
    fn add(&mut self, o: &Pages) {
        self.committed += o.committed;
        self.ws += o.ws;
        self.ws_private += o.ws_private;
        self.ws_shareable += o.ws_shareable;
        self.ws_shared += o.ws_shared;
    }
}

/// One row: a run of a Windows region inside one guest mapping (or
/// outside every guest mapping).
pub struct Row {
    pub start: usize,
    pub end: usize,
    pub win: WinType,
    pub protect: u32,
    pub alloc_base: usize,
    pub win_file: String,
    pub guest: Option<GuestMap>,
    pub category: String,
    pub pages: Pages,
}

impl Row {
    /// How the guest mapping is backed: `view` (a section of the file),
    /// `copy` (private memory filled from the file), `anon` or `host`.
    pub fn backing(&self) -> &'static str {
        match &self.guest {
            None => "host",
            // An object the linker named: copied, or a view of its file.
            Some(g) if g.name.starts_with("[elf]") => match self.win {
                WinType::Private => "elf-copy",
                _ => "view",
            },
            Some(g) if g.name.starts_with('/') => match self.win {
                WinType::Private => "copy",
                _ => "view",
            },
            Some(g) if g.name.is_empty() && self.win == WinType::Mapped => "view",
            Some(_) => "anon",
        }
    }
}

fn kib(p: u64) -> u64 {
    p * 4
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// The per-region CSV.
pub fn rows_csv(rows: &[Row]) -> String {
    let mut s = String::from(
        "start,end,win_type,win_protect,alloc_base,win_file,guest_perms,guest_name,backing,category,committed_kib,ws_kib,ws_private_kib,ws_shareable_kib,ws_shared_kib\n",
    );
    for r in rows {
        let _ = writeln!(
            s,
            "{:x},{:x},{},{:#x},{:x},{},{},{},{},{},{},{},{},{},{}",
            r.start,
            r.end,
            r.win.name(),
            r.protect,
            r.alloc_base,
            csv_field(&r.win_file),
            r.guest.as_ref().map(|g| g.perms.as_str()).unwrap_or(""),
            csv_field(r.guest.as_ref().map(|g| g.name.as_str()).unwrap_or("")),
            r.backing(),
            csv_field(&r.category),
            kib(r.pages.committed),
            kib(r.pages.ws),
            kib(r.pages.ws_private),
            kib(r.pages.ws_shareable),
            kib(r.pages.ws_shared),
        );
    }
    s
}

/// The summary: one row per category and backing, largest private
/// working set first.
pub fn summary_csv(rows: &[Row]) -> String {
    let mut by: BTreeMap<(String, &'static str), Pages> = BTreeMap::new();
    let mut total = Pages::default();
    for r in rows {
        by.entry((r.category.clone(), r.backing()))
            .or_default()
            .add(&r.pages);
        total.add(&r.pages);
    }
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.ws_private.cmp(&a.1.ws_private));
    let mut s = String::from(
        "category,backing,committed_kib,ws_kib,ws_private_kib,ws_shareable_kib,ws_shared_kib\n",
    );
    for ((c, b), p) in v
        .iter()
        .chain(std::iter::once(&(("total".to_string(), ""), total)))
    {
        let _ = writeln!(
            s,
            "{},{},{},{},{},{},{}",
            csv_field(c),
            b,
            kib(p.committed),
            kib(p.ws),
            kib(p.ws_private),
            kib(p.ws_shareable),
            kib(p.ws_shared)
        );
    }
    s
}

pub fn run(o: &Options) -> Result<()> {
    let guest = match &o.guest_maps {
        Some(p) => parse_maps(
            &std::fs::read_to_string(p).map_err(|e| Error::msg(format!("{}: {e}", p.display())))?,
        ),
        None => Vec::new(),
    };
    let rows = walk(o.pid, &guest)?;
    let rows_text = rows_csv(&rows);
    let summary = summary_csv(&rows);
    match &o.out {
        Some(out) => {
            std::fs::write(out, rows_text)
                .map_err(|e| Error::msg(format!("{}: {e}", out.display())))?;
            let mut sum = out.clone().into_os_string();
            sum.push(".summary.csv");
            std::fs::write(&sum, &summary)
                .map_err(|e| Error::msg(format!("{}: {e}", PathBuf::from(&sum).display())))?;
            print!("{summary}");
        }
        None => print!("{rows_text}\n{summary}"),
    }
    Ok(())
}

#[cfg(not(windows))]
fn walk(_pid: u32, _guest: &[GuestMap]) -> Result<Vec<Row>> {
    Err(Error::msg("mem-regions runs on Windows only"))
}

#[cfg(windows)]
fn walk(pid: u32, guest: &[GuestMap]) -> Result<Vec<Row>> {
    win::walk(pid, guest)
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    use windows::Wdk::System::Threading::{NtQueryInformationThread, THREADINFOCLASS};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows::Win32::System::Memory::{
        MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, MEMORY_BASIC_INFORMATION, VirtualQueryEx,
    };
    use windows::Win32::System::ProcessStatus::{
        GetMappedFileNameW, PSAPI_WORKING_SET_EX_INFORMATION, QueryWorkingSetEx,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, OpenThread, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
        THREAD_QUERY_INFORMATION,
    };

    use super::*;

    const PAGE: usize = 4096;

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by this module and is closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// `THREAD_BASIC_INFORMATION` (class 0 of `NtQueryInformationThread`).
    #[repr(C)]
    #[derive(Default)]
    struct ThreadBasic {
        exit_status: i32,
        teb: usize,
        client_id: [usize; 2],
        affinity: usize,
        priority: i32,
        base_priority: i32,
    }

    /// The `[limit, base)` stack ranges of the process's Windows threads,
    /// widened to their whole reservation.
    fn host_stacks(process: HANDLE, pid: u32) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        // SAFETY: plain Win32 calls with owned buffers; handles are closed.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
                return out;
            };
            let snap = Handle(snap);
            let mut te = THREADENTRY32 {
                dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                ..Default::default()
            };
            let mut ok = Thread32First(snap.0, &mut te).is_ok();
            while ok {
                if te.th32OwnerProcessID == pid
                    && let Ok(t) = OpenThread(THREAD_QUERY_INFORMATION, false, te.th32ThreadID)
                {
                    let t = Handle(t);
                    let mut tbi = ThreadBasic::default();
                    let st = NtQueryInformationThread(
                        t.0,
                        THREADINFOCLASS(0),
                        &mut tbi as *mut _ as *mut c_void,
                        std::mem::size_of::<ThreadBasic>() as u32,
                        std::ptr::null_mut(),
                    );
                    if st.is_ok() && tbi.teb != 0 {
                        // NT_TIB: StackBase at 8, StackLimit at 16.
                        let mut tib = [0usize; 3];
                        if ReadProcessMemory(
                            process,
                            tbi.teb as *const c_void,
                            tib.as_mut_ptr() as *mut c_void,
                            std::mem::size_of_val(&tib),
                            None,
                        )
                        .is_ok()
                        {
                            let (base, limit) = (tib[1], tib[2]);
                            let mut mbi = MEMORY_BASIC_INFORMATION::default();
                            if limit != 0
                                && VirtualQueryEx(
                                    process,
                                    Some(limit as *const c_void),
                                    &mut mbi,
                                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                                ) != 0
                            {
                                out.push((mbi.AllocationBase as usize, base));
                            }
                        }
                    }
                }
                ok = Thread32Next(snap.0, &mut te).is_ok();
            }
        }
        out
    }

    pub fn walk(pid: u32, guest: &[GuestMap]) -> Result<Vec<Row>> {
        // SAFETY: OpenProcess returns an owned handle, closed by `Handle`.
        let process =
            unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }
                .map_err(|e| Error::msg(format!("cannot open process {pid}: {e}")))?;
        let process = Handle(process);
        let stacks = host_stacks(process.0, pid);
        let mut rows = Vec::new();
        let mut addr = 0usize;
        loop {
            let mut mbi = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: mbi is a valid out buffer of the given size.
            let n = unsafe {
                VirtualQueryEx(
                    process.0,
                    Some(addr as *const c_void),
                    &mut mbi,
                    std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if n == 0 {
                break;
            }
            let base = mbi.BaseAddress as usize;
            let size = mbi.RegionSize;
            let next = base.saturating_add(size);
            if mbi.State == MEM_COMMIT {
                let win = if mbi.Type == MEM_IMAGE {
                    WinType::Image
                } else if mbi.Type == MEM_MAPPED {
                    WinType::Mapped
                } else {
                    WinType::Private
                };
                let win_file = if win == WinType::Private {
                    String::new()
                } else {
                    let mut buf = [0u16; 1024];
                    // SAFETY: buf is a valid output buffer.
                    let len =
                        unsafe { GetMappedFileNameW(process.0, base as *const c_void, &mut buf) }
                            as usize;
                    String::from_utf16_lossy(&buf[..len.min(buf.len())])
                };
                let alloc_base = mbi.AllocationBase as usize;
                let host_stack = stacks.iter().any(|&(lo, hi)| base >= lo && base < hi);
                // Working set state of every page of the region.
                let pages = size / PAGE;
                let mut ws: Vec<PSAPI_WORKING_SET_EX_INFORMATION> = (0..pages)
                    .map(|i| PSAPI_WORKING_SET_EX_INFORMATION {
                        VirtualAddress: (base + i * PAGE) as *mut c_void,
                        ..Default::default()
                    })
                    .collect();
                for chunk in ws.chunks_mut(65536) {
                    // SAFETY: the buffer holds `chunk.len()` entries.
                    let _ = unsafe {
                        QueryWorkingSetEx(
                            process.0,
                            chunk.as_mut_ptr() as *mut c_void,
                            std::mem::size_of_val(chunk) as u32,
                        )
                    };
                }
                // Split the region at guest mapping boundaries.
                let mut a = base;
                while a < next {
                    // Guest maps are sorted and do not overlap.
                    let i = guest.partition_point(|g| g.end <= a);
                    let g = guest.get(i).filter(|g| g.start <= a);
                    let b = match (g, guest.get(i)) {
                        (Some(g), _) => g.end.min(next),
                        (None, Some(n)) => n.start.min(next),
                        (None, None) => next,
                    };
                    let mut p = Pages::default();
                    for e in &ws[(a - base) / PAGE..(b - base) / PAGE] {
                        // SAFETY: reading the union's flags word.
                        let f = unsafe { e.VirtualAttributes.Flags };
                        p.committed += 1;
                        if f & 1 != 0 {
                            p.ws += 1;
                            let shared = f & (1 << 15) != 0;
                            let count = (f >> 1) & 7;
                            if shared {
                                p.ws_shareable += 1;
                                if count > 1 {
                                    p.ws_shared += 1;
                                }
                            } else {
                                p.ws_private += 1;
                            }
                        }
                    }
                    let category = categorize(g, win, &win_file, host_stack);
                    rows.push(Row {
                        start: a,
                        end: b,
                        win,
                        protect: mbi.Protect.0,
                        alloc_base,
                        win_file: win_file.clone(),
                        guest: g.cloned(),
                        category,
                        pages: p,
                    });
                    a = b;
                }
            }
            if next <= addr {
                break;
            }
            addr = next;
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lx_maps() {
        let t = "12c00000-13000000 rw-p 00000000 00:00 0                          [anon:dalvik-main space (region space)]\n\
                 70000000-70100000 r--p 00000000 00:00 0\n\
                 7f0000001000-7f0000002000 r-xp 00001000 00:00 0                          /system/lib64/libart.so\n";
        let m = parse_maps(t);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].name, "[anon:dalvik-main space (region space)]");
        assert_eq!(m[1].name, "");
        assert_eq!(m[2].start, 0x7f0000001000);
        assert_eq!(m[2].perms, "r-xp");
    }

    fn g(name: &str, perms: &str) -> GuestMap {
        GuestMap {
            start: 0,
            end: 4096,
            perms: perms.into(),
            name: name.into(),
        }
    }

    #[test]
    fn categories() {
        let c = |n: &str, p: &str| categorize(Some(&g(n, p)), WinType::Private, "", false);
        assert_eq!(
            c("[anon:dalvik-main space (region space)]", "rw-p"),
            "Java heap (spaces)"
        );
        assert_eq!(
            c("[anon:dalvik-jit-code-cache]", "r-xp"),
            "JIT code and data cache"
        );
        assert_eq!(
            c("[anon:dalvik-LinearAlloc]", "rw-p"),
            "ART LinearAlloc (class metadata)"
        );
        assert_eq!(c("[anon:scudo:primary]", "rw-p"), "malloc arenas (scudo)");
        assert_eq!(c("[anon:stack_and_tls:123]", "rw-p"), "guest thread stacks");
        assert_eq!(
            c("/system/lib64/libart.so", "r-xp"),
            ".so text: libart and ART libraries"
        );
        assert_eq!(
            c("/system/lib64/libc.so", "rw-p"),
            ".so data: other libraries"
        );
        assert_eq!(
            c("/system/framework/x86_64/boot-framework.oat", "r-xp"),
            "boot image (.art, .oat)"
        );
        assert_eq!(c("/system/fonts/Roboto-Regular.ttf", "r--p"), "fonts");
        assert_eq!(c("/system/usr/icu/icudt72l.dat", "r--p"), "ICU data");
        assert_eq!(
            c("/data/app/x/oat/x86_64/base.odex", "r--p"),
            "app odex, vdex, art"
        );
        assert_eq!(
            c("/system/framework/framework.jar", "r--p"),
            "framework jars and APKs (resources, dex)"
        );
        assert_eq!(c("", "rw-p"), "guest anonymous, unnamed");
        assert_eq!(
            c("[elf]/system/lib64/libhwui.so", "r-xp"),
            ".so text: graphics libraries"
        );
        assert_eq!(
            categorize(
                None,
                WinType::Image,
                r"\Device\HarddiskVolume3\x\libGLESv2.dll",
                false
            ),
            "host DLLs: ANGLE and graphics driver"
        );
        assert_eq!(
            categorize(None, WinType::Private, "", true),
            "host thread stacks"
        );
    }

    #[test]
    fn backing_of_rows() {
        let row = |name: &str, win: WinType| Row {
            start: 0,
            end: 4096,
            win,
            protect: 0,
            alloc_base: 0,
            win_file: String::new(),
            guest: Some(g(name, "r--p")),
            category: String::new(),
            pages: Pages::default(),
        };
        assert_eq!(
            row("/system/lib64/libc.so", WinType::Private).backing(),
            "copy"
        );
        assert_eq!(
            row("/system/lib64/libc.so", WinType::Mapped).backing(),
            "view"
        );
        assert_eq!(row("[anon:x]", WinType::Private).backing(), "anon");
    }
}
