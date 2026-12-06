# 0173 - Boot image pages kept clean: the start-up fixup done once by sysd

**Status:** accepted, 2026-12-06 (option 2, decided by the maintainer;
fix 3 of [the memory baseline](../plan/memory-baseline.md#ranked-fixes))

## Context
Every app process holds about 15.5 MiB of private copies of the shared
boot image view (ADR 0035, ADR 0038). `cargo xtask boot-image-writes`
(this change) reads each private page of the `.art` images in a running
process, compares it with the file and attributes every changed word to
its image section and ART field. Run on Notally 6.2, 2048 1.4.2 and Editor
1.98 (`app-sweep --stage window`, framework boot image extension compiled,
main at `3e56585e`, sampled 30 s after start) and the system server:

| Where the written pages are | MiB per app |
| --- | ---: |
| ArtMethods section (framework extension 10.3, core images 2.4) | 13.1 |
| Objects section: class static fields (class initialisation) | 1.4 |
| Objects: `Class.name_` (the `getName()` cache) | 0.5 |
| Objects: other `Class` fields, lock words, a few instances | 0.5 |
| ArtFields, unchanged copies | 0.1 |
| **Total (3,984 to 3,999 pages; system server 3,691)** | **15.6** |

The ArtMethods pages come from one loop in `ClassLinker::AddImageSpace`
that runs in every process that is not zygote. For each method it:

- writes `data_` from a code item offset to a pointer into the dex file
  (`SetCodeItem`). This accounts for 748,000 changed words, and it is the
  majority on 3,357 pages.
- resets the hotness counter (4,600 words), after clearing the
  "memory shared" access flag that zygote's children keep.
- replaces the nterp trampoline entry point with libart's nterp entry
  (16,900 words).

Across the three apps, only 100 of the 3,930 common private pages are
identical, and none of the `data_` pages are. The boot class path dex
files (in the `.vdex` files) are mapped wherever lx places them, so the
pointers differ in every process. The static fields point into each
process's own heap.

## Options
1. **Template process, its written pages shared.** A sysd-owned process
   starts ART, and its written boot image pages become the view that
   later processes map.
   - Of the 15.6 MiB, it can share only what is the same in every
     process. That is nothing today, and about 13 MiB once the dex files
     and libart sit at fixed addresses.
   - It cannot share the static fields without also sharing the heap
     they point to, which is zygote's fork. Windows cannot fork into
     another AppContainer, and ADR 0035 rules out a generic warm pool.
   - It needs a template run, a snapshot format and an invalidation
     rule, all outside every app's container so that no app's data can
     reach the shared pages.
   - Saving: about 13 MiB. Start time: unchanged. Complexity: high.
2. **Avoid the writes: sysd applies the start-up fixup in the view
   file.**
   - sysd places the boot class path `.vdex` files in the view at fixed
     addresses, as it already does for the `.oat` segments.
   - When it builds the view file, sysd writes each ArtMethod's final
     `data_`, hotness value and flags (it keeps the memory-shared flag, as
     a zygote child does).
   - A small ART patch (`defined(ANDRUNA)`) makes the loop write only
     where the value differs. It also keeps the memory-shared flag for an
     image marked as fixed up by Andruna.
   - The nterp entry point is written into the view only if libart has a
     fixed address. Otherwise the oat file's trampoline stays, and only
     the nterp-to-nterp fast call is lost; to be measured.
   - Saving: about 13 MiB per app and about 12 MiB in the system server.
     What remains is about 2.5 MiB (static fields, name cache), close to
     the 3 MiB that the ART guide shows on Android.
   - Start time: the loop over about 430,000 methods writes nothing, and
     about 3,300 copy-on-write faults are gone. That is estimated at 10
     to 20 ms less per start, not yet measured.
   - Security: unchanged. The view stays read-only, and it is built by
     sysd from system files that no app can write.
   - Complexity: medium. It takes the view layout, the fixup and a test
     in `andruna-sysd` (`apps/bootimage.rs`), plus one ART patch of a few
     dozen lines.
3. **Do nothing.** It costs 15.6 MiB per process, about 10% of an app's
   private working set.

## Decision (proposed)
Option 2. The view file carries the boot image as a process sees it after
start-up, with the dex files at fixed addresses. ART writes a boot image
word only when its value changes. The static fields and the name cache
stay private, as on Android outside zygote's preload.

## Consequences
- The view grows by the boot class path `.vdex` files (56 MiB with
  the framework extension). This is shared, read-only, file-backed memory that is
  read on demand. It adds no private memory.
- The view file depends on the ART build: the code item layout and the
  hotness threshold. Its name gains the ART build's checksum, so a new
  ART build rebuilds it.
- ADR 0035: option 2 (suspended start in the container) is unchanged, and
  no warm or template process is needed for this.
- ADR 0172 (app-owned windows): no interaction. The window and graphics
  memory are fix 2.
- The ELF shared views (ADR 0171): if they give libart a fixed address,
  the nterp entry points move into the view as well.
- To verify after the change: rerun `boot-image-writes` (target: under 3
  MiB private per app), and measure the start time over 15 runs.

## Implementation (2026-12-06)
- sysd (`crates/andruna-sysd/src/apps/artfix.rs`, `bootimage.rs`) places
  each image's `.vdex` file in the view below the image base and writes
  each ArtMethod's final `data_`. lx places a `.vdex` file of the view
  there when ART maps it without an address. This happens only when
  libart has ART patch 0007, found by its text
  `andruna-boot-image-fixup-v1`.
- Not after the images: ART reserves the address range right after the
  boot image for its non-moving space (64 MiB, the extra part of the boot
  image reservation) before it opens the `.vdex` files it keeps.
- ART opens each boot image `.vdex` twice: once to validate the oat file
  (`BootImageLayout`, unmapped right after) and once for the image space
  it keeps. Both mappings are `rw-p`. lx marks an unmapped copy-on-write
  run of the view pristine again when Windows still reports every page as
  copy-on-write (never written), so the second mapping gets the place the
  first one left.
- ART patch 0007 keeps the memory-shared flag of boot image methods (so
  the hotness counters are not written either) and writes `data_` only
  when it changes. When a dex file is not where the view expects it, it
  reads the code item offsets from the image file, its ArtMethods section
  once per image.
- libart has no fixed address (ADR 0171 is not in place). On arm64 the
  oat file's nterp trampoline stays. On x86_64, which runs without nterp,
  the view holds the oat file's quick-to-interpreter bridge trampoline.

## First measurement (2026-12-06): not effective
With the `.vdex` files after the images, boot image private pages did not
change (Notally 15.60 to 15.65 MiB, 2048 15.46 to 15.46, Editor 15.58 to
15.66, system server 14.4 to 14.4) and the time to first frame was
slower (medians of five runs: Notally 780 to 1405 ms, 2048 647 to 1323,
Editor 2467 to 4910; before and after not interleaved): the non-moving
space took the `.vdex` files' place, so the patch read every offset from
the image file, one read per method. The layout above is the fix.

## Measured (2026-12-06)
Branch `land/boot-image` at `f6a88cae`, before and after interleaved on
the same staged outputs with only libart swapped
([memory baseline](../plan/memory-baseline.md#the-fix-vdex-files-below-the-image-base)):

- Boot image private pages: Notally 15.60 to 5.98 MiB, 2048 15.46 to
  5.82, Editor 15.58 to 5.96, system server 14.4 to 4.4. About 9.6 MiB
  less per app, short of the 2.5 MiB estimate: the core images'
  ArtMethods pages are still mostly private (not broken down).
- Time to first frame, medians of five runs: Notally 865 to 884 ms, 2048
  675 to 656, Editor 1551 to 1570, within the run-to-run spread.
