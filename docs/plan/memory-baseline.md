# Memory baseline per app process

Date 2026-12-04, main at `a0a9086`. Question: is the target of
[05-performance.md](../spec/05-performance.md) ("private memory per app
process beyond the app" under 60 MB: private working set after the first
frame, minus the app's Java heap and native allocations) reachable, and
why are we far from it today?

Short answer: today each app costs about 150 MiB of private working set,
of which about 14 MiB is the app's own heaps, so about **136 to 141 MiB
beyond the app**. Four items explain about 105 MiB of it, and each has a
known fix. With all four, the estimate is 55 to 65 MiB: the target is
reachable, but only with every fix below, and the graphics part is the
least certain.

## Setup

- Guest stages from the farm (`cargo xtask stage-dev`): framework and
  framework-java from run 47296395571 (`a0a9086`), the other stages from
  earlier main runs; framework boot image extension compiled
  (`stage-dev --boot-ext`); `andruna-services.jar` built locally.
- Release `andruna-sysd.exe`, `andruna-app.exe`, `andruna-elf.exe`
  (x86_64-pc-windows-gnullvm) from this branch.
- `cargo xtask app-sweep --stage window --survive 50` with Notally 6.2,
  2048 1.4.2 and Editor 1.98, each in its window (phone portrait), one
  after another, with `ANDRUNA_APP_ENV=ANDRUNA_MEMORY_MAPS=1`.
- A sampler (not checked in) took, 12 s and 42 s after each
  `andruna-app.exe` appeared (first frame is 2 to 5 s after start), the
  performance counters (`WorkingSet`, `WorkingSetPrivate`,
  `PrivateBytes`, GPU process memory) and ran
  `cargo xtask mem-regions` with the guest maps the process wrote.
- Machine: Core Ultra 7 258V (integrated GPU), 32 GB, Windows 11 build
  26300. **Not idle:** other agents were building (7 to 31 cargo, rustc
  and java processes during the samples, about 7 GB of RAM free), and
  another agent's Andruna instance was running; the sampler only read
  processes of this run's runtime folder. Load changes timing, not the
  page counts below, which were stable between the 12 s and 42 s samples
  (within 1 MiB except one Editor sample, see below).

### The tool

`cargo xtask mem-regions --pid <pid> [--guest-maps <file>] [--out <csv>]`
walks every committed region (`VirtualQueryEx`), asks `QueryWorkingSetEx`
for every page (in the working set, shareable, share count), names mapped
and image regions by file, marks Windows thread stacks (from the TEBs),
and splits regions by the guest's `/proc/self/maps`. andruna-app writes
those maps when `ANDRUNA_MEMORY_MAPS` is set and a request file
`andruna-maps-<pid>.req` appears in its data directory; lines in an ELF
object the linker loaded are named `[elf]<path>`. Output: one CSV row per
region piece, and a summary by category. Checked against `explorer.exe`:
145.9 MiB private by the tool, 149.5 MiB `WorkingSetPrivate` (the counter
also counts page-table and other pages the tool does not see).

## Numbers per process

MiB, sample 42 s after the process started (about 40 s after the first
frame). "Private WS" is `WorkingSetPrivate`; commit is `PrivateBytes`;
"GPU shared" is the counter `GPU Process Memory\Shared Usage` (system RAM
the integrated GPU uses for this process, not in the working set).

| Process | Working set | Private WS | Shareable WS | Commit | GPU shared |
| --- | ---: | ---: | ---: | ---: | ---: |
| Editor 1.98 | 255 | 149 | 106 | 307 | 32 |
| Notally 6.2 | 261 | 152 | 110 | 324 | 25 |
| 2048 1.4.2 | 257 | 144 | 113 | 316 | 27 |
| System server (no window) | 163 | 100 | 63 | 248 | 0 |
| andruna-sysd.exe (compositor) | 85 to 102 | 35 to 50 | - | 55 to 72 | 18 to 27 |

The shared working set (all of the shareable pages here had a share
count above one) is the boot image view (47 to 59 MiB), Windows and
graphics DLLs (37 to 40 MiB) and ICU and fonts (1 to 4 MiB): paid once
for all processes.

One exception to "stable": Editor grew from 152 to 176 MiB private between
16 s and 44 s in one run (a second run stayed flat); not investigated.
sysd's private working set grew from 35 to 49 MiB as task windows were
opened and closed and did not come back.

### Three apps at once: not measured

`app-sweep --keep-installed` still ends each app (sysd reports
`killed=true`) before it starts the next one, and Notally crashed once in
that run (exit `0xE0A00009`), so at no point were three apps open
together. The private working set is by definition not shared, so the
cost of N apps is the system server and sysd once plus N times the
per-app private set; the boot image and DLL pages are shared already (see
the share counts above). A harness that keeps several apps running is
still needed to confirm this and to see the compositor's growth.

## Where the private memory goes (Editor, private WS 150 MiB)

From `mem-regions` with the guest maps; Notally and 2048 within a few MiB
of each line except where noted.

| Category | Private | How it is backed | Shareable in principle? |
| --- | ---: | --- | --- |
| Host private: Rust and Windows heaps, lx tables, graphics driver | 66.6 | private | part: see below |
| ELF libraries, text (`r-x`) | 33.1 | private copies | **yes** (position-independent, never written) |
| ELF libraries, read-only and RELRO | 12.8 | private copies | read-only part yes; RELRO only at a fixed address |
| Boot image `.art` (written pages) | 15.5 | copy-on-write of the shared view | mostly; Android keeps about 3 MiB dirty |
| Malloc arenas (scudo) | 8.7 | anonymous | no (the app's own) |
| Java heap spaces | 5.0 | anonymous | no (the app's own) |
| ELF libraries, data and `.bss` | 2.2 | private | no |
| Windows and graphics DLLs, private pages | 3.5 | image | no (relocations, data) |
| Binder buffer, guest stacks, LinearAlloc, ART tables, host stacks | 3.4 | anonymous | no |
| App odex (Notally: 8.1, Editor: 0.6) | 0.6 | private copy of an executable mapping | **yes** |
| Total | 150.1 | | |

Detail:

- **ELF libraries: 48 MiB, all copies.** Every page of every guest `.so`
  is Windows private memory. Largest: libhwui 14.6, libart 12.0,
  libicui18n 2.9, libandroid_runtime 2.3, libicuuc 2.0, libcrypto 1.9,
  libgui, libc++ and libjavacore 1.3 each. The same 48 MiB is in the
  system server, so it is copied once per process. Cause: the linker maps
  each segment read-write at a fixed address inside the object's
  reservation and lx makes a section view only when address and file
  offset agree modulo 64 KiB, which ELF segments (4 KiB aligned) rarely
  do; otherwise it fills private memory from the file
  (crates/andruna-linker/src/image.rs, crates/andruna-lx/src/mem/file.rs).
  Text is not relocated (no text relocations), so these pages are
  identical in every process.
- **Boot image: shared, as designed.** sysd maps one section at
  `0x60000000` (`boot_image_ready ... size=182714368`), and 47 to 59 MiB
  of it is in the working set with a share count above one. Not copied,
  not relocated per process. What is private is 15.5 MiB of the `.art`
  images (`rw-p`, `PAGE_WRITECOPY` turned `PAGE_READWRITE`): pages the
  runtime wrote (class initialisation, dex cache and hash table updates,
  GC marking). On Android these writes happen once in zygote before fork;
  the ART guide's system server sample has about 3 MiB of the boot `.art`
  private dirty.
- **Host private: 66.6 MiB in an app with a window, 28.1 MiB in the
  system server.** The difference, about 38 MiB, comes with the window:
  ANGLE, the D3D11 driver and the surface. Of it, one allocation of 14.3
  MiB is write-combined (`PAGE_READWRITE | PAGE_WRITECOMBINE`), which only
  the graphics driver makes. The remaining 28 MiB common to both processes
  is not broken down yet (lx's tables, Rust heaps, the Windows heap of
  andruna-app). Next step there: per-heap counters inside andruna-app.
- **App odex.** Notally's 8.1 MiB of compiled code is a private copy: lx
  makes a non-executable view into copies when it is made executable. It
  grows with the app's compiled code.
- **ICU data and fonts:** mapped views, shared, under 1 MiB private.
  ICU is not copied.
- **JIT code cache, thread stacks:** committed (32 and 25 MiB of commit)
  but under 1 MiB in the working set after lazy commit.
- **Commit (300 to 320 MiB per app)** is mostly the boot image view (230
  MiB of committed view, charged as the section's commit once), the JIT
  cache and stacks reserved and committed whole, and the DLLs' commit.

## Ranked fixes

Savings are per app process (and per system server), private working set,
estimated from the measured categories.

| # | Fix | Saving | Effort | Where |
| --- | --- | ---: | --- | --- |
| 1 | Map ELF text and read-only segments as shared file views: place each object so that its segments' address and file offset agree modulo 64 KiB (or build guest libraries with 64 KiB `max-page-size`), map text read-execute from a section created with execute access, and never through a read-write copy | 40 to 45 | medium (linker and lx; libraries' alignment in the farm) | andruna-linker image.rs, lx mem/file.rs, farm build flags |
| 2 | Graphics in the app process: find and cut the 38 MiB that comes with a window (driver staging and write-combined buffers, swap chain count and size, ANGLE caches; one D3D11 device per process) | 15 to 25 (uncertain) | medium to high; needs a D3D11 and ANGLE breakdown first | andruna-gles, ANGLE configuration, compositor |
| 3 | Keep boot image `.art` pages clean: pre-initialise in a template process and share the written pages (the warm process of ADR 0035, a zygote-like snapshot), or find which writes can be avoided | 10 to 12 | high | sysd boot image, ART patches |
| 4 | Executable views for compiled app code (odex) and JIT-free framework: open with execute access and map `PAGE_EXECUTE_WRITECOPY` from the start, instead of converting a view to copies | 1 to 8 (grows with the app) | low | lx mem/file.rs |
| 5 | Break down the 28 MiB common host private (lx tables, Rust heaps) and trim it | 5 to 15 (unknown) | unknown until measured | andruna-app, andruna-lx |

Arithmetic for Editor: 136 MiB beyond the app (150.1 minus 5.0 Java heap
and 8.7 scudo); minus 42 (fix 1), 20 (fix 2), 11 (fix 3) and 1 to 8
(fix 4) gives 55 to 62 MiB. Fix 1 alone brings it to about 94 MiB, and
also takes 42 MiB off the system server.

The 60 MB target is reachable, but only with fixes 1 to 3 all done; fix 5
is the margin. Fixes 1 and 4 belong to the current performance work
(phase 6) and are low-risk; fix 3 is architecture (warm processes, ADR
0035) and needs a decision.

## Fixes 1 and 4: measured (2026-12-04)

[ADR 0171](../decisions/0171-shared-views-for-elf-segments.md), branch
`p6-memory-shared-views`. Same setup as above (window stage, sample 40 to
45 s after start, `mem-regions` with the guest maps), one run each, with
the farm's guest libraries as they are (linked for 4 KiB pages). Before:
main at `ea5c31a`; after: the branch's andruna-sysd, andruna-app and
andruna-elf.

| Process | Private WS before | After | Saved |
| --- | ---: | ---: | ---: |
| Editor 1.98 | 148.9 | 115.3 | 33.6 |
| Notally 6.2 | 151.4 | 111.9 | 39.5 |
| System server (no window) | 100.7 | 68.2 | 32.5 |

Where it comes from (Editor, private MiB; the other processes within
0.5 MiB except Notally's odex):

| Part | Before | After |
| --- | ---: | ---: |
| ELF text (`r-x`) | 33.1 | 1.8 (copied heads of segments sharing a 64 KiB block) |
| ELF read-only and RELRO (`r--`) | 12.8 | 12.1 |
| ELF data and `.bss` | 2.2 | 2.0 |
| App odex (Notally) | 8.1 | under 0.1 |
| App odex (Editor) | 0.6 | under 0.1 |

- Text is a view of the file in every process, shared (`r-x`, from a
  section with execute access): 31 MiB per process.
- Read-only data and RELRO stay private copies with 4 KiB libraries:
  with lld's layout only one class of segments can agree with the file
  modulo 64 KiB, and the linker aligns the code (6.3 MiB in libraries
  opened by guest path, 5.8 MiB in those opened by Windows handle, which
  lx names `[elf]`). How much of the 12.1 MiB is RELRO, which relocation
  writes and which stays private by design, was not split out. The
  read-only part becomes shared once the guest libraries are linked with
  `-z max-page-size=65536` (`aosp/cmake/toolchain-android-elf.cmake`,
  from this change); the farm run on the branch builds them. Not yet
  measured with those libraries.
- Compiled app code: ART maps the odex without execute and then makes it
  executable; that was a copy, now it stays a view (fix 4). Notally's 8.1
  MiB is gone; Editor's 0.6 MiB too.
- Apps' own native libraries (4 KiB or 16 KiB alignment) get the same
  treatment as the farm's 4 KiB libraries: their code is shared.

Remaining arithmetic for Editor: 115 MiB private, 102 beyond the app;
fixes 2, 3 and 5 are still open.

## Comparison with Android

Android does not publish a reference number for a simple app, and the
measures differ (PSS divides shared pages between processes; Windows'
private working set does not count them at all). Public samples:

- The memory guide's `dumpsys meminfo` sample of an app under memory
  pressure: TOTAL PSS 33 MB, TOTAL RSS 168 MB, most of its heaps in ZRAM
  ([Quick assessment tools](https://developer.android.com/topic/performance/memory/guide/tools-overview)).
  Its "System" line (31.8 MB of PSS) is the share of zygote's boot image
  and libraries, which on Andruna is the shared working set.
- The ART memory mapping guide's system server: boot `.art` private dirty
  3.2 MB, total private dirty 191 MB
  ([Analyzing ART memory mappings](https://android.googlesource.com/platform/art/+/4e35a8f689/MEMORY_MAPPING_GUIDE.md)).

The difference that matters: on Android, libraries and the boot image are
mapped from zygote before fork, so the libraries' text and the boot image
pages written during preloading are shared by every app. Andruna shares
the boot image view but copies every library and re-dirties the `.art`
pages in each process; these two are 57 to 60 MiB of the gap.

## Reproducing

```
cargo xtask stage-dev
cargo xtask stage-dev --no-fetch --no-services --boot-ext
cargo build -p andruna-sysd -p andruna-app --release --target x86_64-pc-windows-gnullvm
cargo build -p andruna-linker --bin andruna-elf --release --target x86_64-pc-windows-gnullvm
set ANDRUNA_APP_ENV=ANDRUNA_MEMORY_MAPS=1
cargo xtask app-sweep --stage window --survive 50 --out out/app-sweep-mem --app com.omgodse.notally --app org.secuso.privacyfriendly2048 --app org.billthefarmer.editor
```

While an app runs: create `andruna-maps-<pid>.req` in
`out/app-sweep-mem/root/data/<package>`, wait for
`andruna-maps-<pid>.txt`, then
`cargo xtask mem-regions --pid <pid> --guest-maps <that file> --out <csv>`.
