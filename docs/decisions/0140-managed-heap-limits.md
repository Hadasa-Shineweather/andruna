# 0140 - The managed heap's limits are a phone's

**Status:** proposed, 2026-12-02

## Context
Andruna's property area had no `dalvik.vm.heap*` properties, so
AndroidRuntime started every app with ART's defaults: a 16 MB heap
(`-Xmx16m`, growth limit 16 MB). Apps written for phones expect far more.
DirGo (a map app) ends in `onResume` with `OutOfMemoryError: ... growth
limit 16777216` while it builds its points of interest, and
`ActivityManager.getMemoryClass()` reported 16, which apps use to size
their caches.

## Decision
The property area (`crates/andruna-lx/src/properties.rs`, ADR 0019)
defines the heap properties AndroidRuntime passes to ART, with the values
of AOSP's phone configurations in frameworks/native/build: those of
`phone-xhdpi-2048-dalvik-heap.mk` (2 GB phones: heap size, start size,
free limits, target utilization) with the growth limit of
`phone-xhdpi-6144-dalvik-heap.mk` (6 GB phones, 256 MB), since a PC has at
least the memory of the larger phones:

| Property | Value | ART option |
|---|---|---|
| `dalvik.vm.heapsize` | 512m | `-Xmx` (the `largeHeap` limit) |
| `dalvik.vm.heapgrowthlimit` | 256m | `-XX:HeapGrowthLimit` (every other app) |
| `dalvik.vm.heapstartsize` | 8m | `-Xms` |
| `dalvik.vm.heapminfree` | 512k | `-XX:HeapMinFree` |
| `dalvik.vm.heapmaxfree` | 8m | `-XX:HeapMaxFree` |
| `dalvik.vm.heaptargetutilization` | 0.75 | `-XX:HeapTargetUtilization` |

An app gets 256 MB (`getMemoryClass()` = 256); an app that declares
`android:largeHeap` gets 512 MB (`getLargeMemoryClass()` = 512). The values
are the same on every PC: they are limits, not reservations of RAM. They
do not follow the PC's RAM, as a phone's do not change at run time.

## Consequences
- Apps that ran out of a 16 MB heap get the heap a phone gives them;
  `getMemoryClass()` answers what apps expect.
- ART's concurrent copying collector maps its region space at twice the
  heap size (`-Xmx`), readable and writable, when the runtime starts.
  On Linux that is address space only. Andruna's Linux layer commits a
  writable private mapping when it is created (`crates/andruna-lx/src/mem.rs`,
  "Deviations from Linux"), so every app process charges about 1 GB
  against the Windows commit limit at start, while its working set stays
  what it uses. Measured on the development PC (window stage, DirGo and
  Markor, largest values of each guest process): commit 1.3 to 2.2 GB
  per app process with a working set of 160 to 520 MB, against 0.4 to
  1.4 GB of commit with the 16 MB heap. DirGo, which ended with
  `OutOfMemoryError` before, reaches its first frame and stays alive.
  A PC with little RAM and a small page file reaches its commit limit
  after a few apps. Proposed fix: lx reserves writable private mappings
  and commits their pages on first touch (the access violation handler
  commits the 64 KiB block and retries), as Linux overcommits; until then
  this is recorded in `docs/plan/quality-debt.md`.
- `FrameworkBasics` checks the memory class; the property test checks the
  values.
