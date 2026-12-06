//! Measurement aid (docs/plan/memory-baseline.md): with
//! `ANDRUNA_MEMORY_MAPS` set (sysd passes it through `ANDRUNA_APP_ENV`),
//! a thread writes lx's `/proc/self/maps` to `andruna-maps-<pid>.txt` in
//! the process's starting directory (its data directory) each time a file
//! `andruna-maps-<pid>.req` appears there, and removes the request.
//! `cargo xtask mem-regions --guest-maps` reads it to attribute the
//! process's Windows pages to guest mappings. Off by default; nothing runs
//! without the variable.
//!
//! The same request also writes `andruna-heap-<pid>.txt`: the process's
//! Windows heaps (committed bytes and bytes in use, from `HeapWalk`) and,
//! when `ANDRUNA_MEMORY_SITES` is set too, the live Rust heap by
//! allocation site ([`crate::alloc_sites`]).
//!
//! Lines without a name that lie in an ELF object the linker loaded get
//! the object's path, prefixed with `[elf]`: segments the linker copied
//! into anonymous memory (objects not opened through lx, and `.bss`), whose
//! file lx does not know.

use std::path::PathBuf;
use std::time::Duration;

/// Starts the thread when `ANDRUNA_MEMORY_MAPS` is set.
pub fn start() {
    if std::env::var_os("ANDRUNA_MEMORY_MAPS").is_none() {
        return;
    }
    let Ok(dir) = std::env::current_dir() else {
        return;
    };
    let pid = std::process::id();
    let req: PathBuf = dir.join(format!("andruna-maps-{pid}.req"));
    let out: PathBuf = dir.join(format!("andruna-maps-{pid}.txt"));
    let heap: PathBuf = dir.join(format!("andruna-heap-{pid}.txt"));
    let _ = std::thread::Builder::new()
        .name("memory-maps".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(300));
                if req.exists() {
                    let _ = std::fs::write(&out, maps_with_objects());
                    let mut h = heaps::report();
                    h.push_str(&crate::alloc_sites::report());
                    let _ = std::fs::write(&heap, h);
                    let _ = std::fs::remove_file(&req);
                }
            }
        });
}

/// lx's maps, with unnamed lines inside a loaded ELF object named after it.
fn maps_with_objects() -> Vec<u8> {
    let objects: Vec<(u64, u64, String)> = andruna_linker::dl::with(|l| {
        l.objects()
            .map(|o| (o.image.base, o.image.base + o.image.size, o.path.clone()))
            .collect()
    })
    .unwrap_or_default();
    let text = String::from_utf8_lossy(&andruna_lx::mem::maps()).into_owned();
    let mut out = String::with_capacity(text.len() * 2);
    for line in text.lines() {
        out.push_str(line);
        let named = line.split_whitespace().count() > 5;
        let start = line
            .split('-')
            .next()
            .and_then(|a| u64::from_str_radix(a, 16).ok());
        if !named
            && let Some(a) = start
            && let Some((_, _, path)) = objects.iter().find(|(b, e, _)| a >= *b && a < *e)
        {
            out.push_str("                          [elf]");
            out.push_str(path);
        }
        out.push('\n');
    }
    out.into_bytes()
}

/// The process's Windows heaps.
mod heaps {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Memory::{
        GetProcessHeaps, HeapLock, HeapUnlock, HeapWalk, PROCESS_HEAP_ENTRY,
    };

    /// `PROCESS_HEAP_REGION` and `PROCESS_HEAP_ENTRY_BUSY`.
    const REGION: u16 = 0x0001;
    const BUSY: u16 = 0x0004;
    /// Blocks at least this large live in their own allocation, outside
    /// the heap's regions.
    const LARGE: u64 = 508 * 1024;

    /// Totals of one heap, in bytes.
    #[derive(Default, Debug, PartialEq, Eq)]
    pub struct Totals {
        pub committed: u64,
        pub uncommitted: u64,
        pub busy: u64,
        pub busy_blocks: u64,
    }

    /// Walks one heap under its lock.
    pub fn walk(h: HANDLE) -> Totals {
        let mut t = Totals::default();
        // SAFETY: a heap handle of this process, locked for the walk and
        // unlocked after it; `e` is the walk's cursor.
        unsafe {
            if HeapLock(h).is_err() {
                return t;
            }
            let mut e = PROCESS_HEAP_ENTRY::default();
            while HeapWalk(h, &mut e).is_ok() {
                if e.wFlags & REGION != 0 {
                    t.committed += e.Anonymous.Region.dwCommittedSize as u64;
                    t.uncommitted += e.Anonymous.Region.dwUnCommittedSize as u64;
                } else if e.wFlags & BUSY != 0 {
                    t.busy += e.cbData as u64;
                    t.busy_blocks += 1;
                    if e.cbData as u64 >= LARGE {
                        t.committed += e.cbData as u64;
                    }
                }
            }
            let _ = HeapUnlock(h);
        }
        t
    }

    /// One line per heap: `# windows heap <handle> committed=...
    /// uncommitted=... busy=... busy_blocks=...`.
    pub fn report() -> String {
        let mut hs = vec![HANDLE::default(); 64];
        // SAFETY: hs is a valid output buffer.
        let n = unsafe { GetProcessHeaps(&mut hs) } as usize;
        let mut out = String::new();
        for h in &hs[..n.min(hs.len())] {
            let t = walk(*h);
            out.push_str(&format!(
                "# windows heap {:#x} committed={} uncommitted={} busy={} busy_blocks={}\n",
                h.0 as usize, t.committed, t.uncommitted, t.busy, t.busy_blocks
            ));
        }
        out
    }

    #[cfg(test)]
    mod tests {
        use windows::Win32::System::Memory::{GetProcessHeap, HEAP_FLAGS, HeapAlloc, HeapFree};

        #[test]
        fn the_process_heap_counts_a_block() {
            // SAFETY: the process heap; the block is freed below.
            let h = unsafe { GetProcessHeap() }.unwrap();
            // SAFETY: as above.
            let p = unsafe { HeapAlloc(h, HEAP_FLAGS(0), 100_000) };
            assert!(!p.is_null());
            let t = super::walk(h);
            // SAFETY: allocated above from the same heap.
            unsafe {
                let _ = HeapFree(h, HEAP_FLAGS(0), Some(p));
            }
            assert!(t.busy >= 100_000, "{t:?}");
            assert!(t.committed >= t.busy, "{t:?}");
            assert!(super::report().contains("# windows heap"));
        }
    }
}
