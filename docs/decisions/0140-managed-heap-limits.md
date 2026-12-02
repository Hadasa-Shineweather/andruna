# 0140 - The managed heap's limits

**Status:** proposed, 2026-12-02

## Context
Andruna's property area had no `dalvik.vm.heap*` properties, so
AndroidRuntime started every app with ART's defaults: a 16 MB heap
(`-Xmx16m`, growth limit 16 MB). Apps written for phones expect far more.
DirGo (a map app) ends with `OutOfMemoryError: ... growth limit 16777216`
while it builds its points of interest, and
`ActivityManager.getMemoryClass()` reported 16, which apps use to size
their caches.

## Decision
The property area (`crates/andruna-lx/src/properties.rs`, ADR 0019)
defines the heap properties AndroidRuntime passes to ART. The values are
those of AOSP's phone configurations in frameworks/native/build:
`phone-xhdpi-1024-dalvik-heap.mk` for the heap size (256 MB),
`phone-xhdpi-2048-dalvik-heap.mk` for the growth limit (192 MB) and the
start size, free limits and target utilization:

| Property | Value | ART option |
|---|---|---|
| `dalvik.vm.heapsize` | 256m | `-Xmx` (the `largeHeap` limit) |
| `dalvik.vm.heapgrowthlimit` | 192m | `-XX:HeapGrowthLimit` (every other app) |
| `dalvik.vm.heapstartsize` | 8m | `-Xms` |
| `dalvik.vm.heapminfree` | 512k | `-XX:HeapMinFree` |
| `dalvik.vm.heapmaxfree` | 8m | `-XX:HeapMaxFree` |
| `dalvik.vm.heaptargetutilization` | 0.75 | `-XX:HeapTargetUtilization` |

An app gets 192 MB (`getMemoryClass()` = 192); an app that declares
`android:largeHeap` gets 256 MB (`getLargeMemoryClass()` = 256). The values
are the same on every PC and do not follow its RAM, as a phone's do not
change at run time.

The larger values of current phones (512 MB heap, 256 MB growth limit)
were tried first and set aside because of the commit charge below; they
are the target once lx commits heap pages on first touch.

## Consequences
- DirGo, which ended with `OutOfMemoryError`, reaches its first frame and
  stays alive; `getMemoryClass()` answers a phone's value.
- ART's concurrent copying collector maps its region space at twice the
  heap size, readable and writable, when the runtime starts. On Linux that
  is address space only; Andruna's Linux layer commits a writable private
  mapping when it is created (`crates/andruna-lx/src/mem.rs`, "Deviations
  from Linux"), so the heap's whole reservation counts against the Windows
  commit limit. Peak commit charge per process, window stage, one app at
  a time on the development PC (working set in parentheses):

  | Values | Notes app | DirGo app | system server |
  |---|---|---|---|
  | none (16 MB) | 487 MB (274) | 588 MB (387), OOM | 396 to 397 MB (158 to 163) |
  | 512m / 256m | 1937 MB (174) | 2203 MB (517) | 1918 to 1921 MB (160) |
  | 256m / 192m | 1164 MB (186) | 1418 MB (518) | 1133 to 1134 MB (160) |

  The chosen values add about 680 to 830 MB of commit per process, not RAM:
  the working set is unchanged. A PC with little RAM and a small page file
  reaches its commit limit after fewer apps. Proper fix, recorded in
  `docs/plan/quality-debt.md`: lx reserves writable private mappings and
  commits their pages on first touch (the access violation handler
  commits the block and retries), as Linux overcommits; then the phone
  values above can be used.
- `FrameworkBasics` checks the memory class; the property test checks the
  values.
