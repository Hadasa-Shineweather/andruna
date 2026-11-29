# Phase 1: runtime core - exit summary

**Status:** 2026-11-28, branch `p1-arm64-conformance`. Every exit criterion
of phase 1 ([roadmap](../roadmap.md)) has evidence on x64 and on ARM64.
The maintainer closes the phase. One gap is open and named below: the lx
conformance suite is not compared with Linux, as the spec describes it.

| Document | What it measures |
| --- | --- |
| [art-on-linker.md](art-on-linker.md) | ART on andruna-linker with bionic: what runs, numbers, start-up, ARM64 |
| [libcore-tests.md](libcore-tests.md) | The selected libcore tests on andruna-app, x64 and ARM64 |
| [lx-conformance.md](lx-conformance.md) | bionic's and libbase's gtest suites through andruna-linker, x64 and ARM64; the stack overflow measurement |

CI runs cited here: `art-arm64.yml` run 46188255478 (ARM64: andruna-app
runs and tests, libcore tests, both suites on ARM64 and x64, the stack
overflow measurement; on main at `a9de3b4`; repeated with the same results
on the rebased branch, run 46190449635) and `libcore-tests.yml` run
46092071393 (x64 libcore tests). The x64 rows marked "laptop" were measured
on the maintainer's machine (Core Ultra 7 258V).

## Exit criteria and evidence

### 1. `andruna-linker` loads AOSP code built as Android ELF (ADR 0013) with bionic

| | x64 | ARM64 |
| --- | --- | --- |
| ART (26 objects: libart, ICU, libcore natives, libc++, bionic) loaded, bound and relocated; dex2oat and dalvikvm's code run | laptop, `art-on-linker.md` | run 46188255478 (`andruna-app on arm64`) |
| The loader's own guest tests (bionic, C++ exceptions, `dlopen`, the vDSO) | laptop | run 46188255478, step "Linker guest tests", passes |
| bionic's and libbase's own test suites built against bionic and run through the loader | 1194 and 324 pass (laptop and CI) | 1194 and 324 pass, run 46188255478 |

### 2. `andruna-app` runs Java programs on ART with JIT and AOT on both architectures

| | x64 | ARM64 |
| --- | --- | --- |
| Hello World, benchmark, fault test, wall-clock probe: interpreter, JIT (default and `-Xjitthreshold:0`), AOT (dex2oat boot image and app odex) | all pass, laptop (`art-on-linker.md`, "What runs") | all pass, run 46188255478: Hello 137 to 148 ms (int), 142 to 148 (JIT), 120 to 129 (AOT); `StackOverflowError` caught in JIT and AOT code |
| `cargo test -p andruna-app` with the ART root (`ANDRUNA_REQUIRE_GUEST=1`) | 9 of 9, laptop (lx round 3) | passes, run 46188255478 |
| dex2oat on the target architecture | boot image about 1 to 1.4 s | boot image 2.8 s, app odex 0.14 to 0.16 s; the arm64 oat size failure was fixed in S1 round 5 |

### 3. Selected libcore tests pass

Selection: 350 test classes of luni's `java.lang`, `java.math`,
`java.util`, `java.io`, `java.nio` and `java.text` (3149 tests). Every
failure is listed in `tests/libcore/expectations.txt` with a category and
a reason. The CI job fails on an unexpected failure.

| Mode | x64 (CI, run 46092071393) | ARM64 (CI, run 46188255478) |
| --- | --- | --- |
| Interpreter | 3092 of 3146, **98.3%** | 3092 of 3146, **98.3%** |
| JIT (boot class path as AOT code) | 3092 of 3146, **98.3%** | 3092 of 3146, **98.3%** |

The two architectures agree test by test. The 54 failures are 26 Linux
layer gaps (inotify, file times, sockets, `statvfs`, `FIONREAD`, mounts),
12 not yet analyzed, 8 that need child processes or device paths, 5 of
the harness, 2 of ICU data and 1 missing XML transformer.

### 4. lx conformance suite green

Read here as: the suites run through the production loader on both
architectures, no test that passed before regresses, and every failure is
explained by a named cause.

| Suite | x64 (CI, `windows-latest`) | ARM64 (CI, `windows-11-arm`) |
| --- | --- | --- |
| libbase (367) | 324 pass, 27 fail, 16 end the process | 324 pass, 27 fail, 16 end the process |
| bionic (1327 x64, 1329 ARM64; 34 death tests excluded) | 1194 pass, 68 fail, 13 skipped, 13 end the process | 1194 pass, 68 fail, 15 skipped, 13 end the process |

Same results test by test; the two extra arm64 tests (SME) are skipped,
since the CPU has no SME. One test is intermittent:
`time.timer_create_SIGEV_SIGNAL` failed in 1 of 3 arm64 runs (0 of 2
x64). The likely cause is that lx interrupts every sleeping thread for a
signal sent to the process (`lx-conformance.md`, ARM64 results), which
is for andruna-lx to fix. Fixed in lx round 4: the waking thread claims
the signal before returning `EINTR` (`lx-conformance.md`, round 4). The causes of what fails are in
`lx-conformance.md`: fork and process creation (about 30 bionic and 12
libbase tests), properties set at run time (no property service before
sysd), ttys, time zone data in andruna-elf's temporary tree, 100 ns clock
resolution reported honestly, and a few single tests.

**Open against the spec.** `03-components.md` and `08-build-test-ci.md`
define the conformance suite as the same test binary run on Linux and on
Windows, with the results compared. There is no Linux run: the
comparison is between Andruna's x64 and ARM64 runs and the causes above,
not with a Linux kernel. The suites are also not a merge gate yet: there
is no expectation list, and `art-arm64.yml` runs on its branches and on
demand, not on every PR. A Linux run of the same guest objects (on a
Linux runner with Android's own dynamic linker) and an expectation file
for `run_gtest.py` would close that gap.

## Stack overflow headroom (ARM64)

Measured with lx's delivery on the alternate stack
(`signal::tests::stack_overflow_is_delivered_on_the_alternate_stack`,
ART's stack layout, run 46188255478). Each column is three runs:

| | x64 CI (8 KiB gap) | ARM64 CI (16 KiB gap) |
| --- | ---: | ---: |
| Used below the faulting stack pointer, release | 4152 to 4672 B | 3472 to 3536 B |
| Same, test profile | 4736 B | 3600 B |
| Handler on the faulting stack (comparison) | 8273 to 8517 B | 11569 to 11649 B |

On ARM64 about 12.6 KiB of the 16 KiB gap stays free. Android's own
8 KiB would leave 4.6 KiB, more than x64 has left. Returning to 8 KiB is
a possible follow-up, not done here (`lx-conformance.md`).

## What phase 1 leaves for later phases

- Linux comparison of the conformance suites, and the suites and the
  arm64 jobs as merge gates.
- andruna-lx: a process-directed signal must interrupt only the thread
  that receives it (the intermittent `timer_create_SIGEV_SIGNAL`; done in
  lx round 4).
- Fork and `posix_spawn` (`lx-conformance.md`, "Fork"), which the
  remaining bionic and libbase failures and 8 libcore tests need.
- Linux layer gaps seen from Java: inotify, file times, sockets other than
  `AF_UNIX`, `statvfs`, `FIONREAD`, mounts (lx round 4 adds all of them;
  `libcore-tests.md` has the tests that pass since).
- nterp on x86_64 (ART patch `art/0003` keeps it off).
- libunwindstack is a stand-in; the boot class path build still lives
  under `spikes/`.
- Numbers from hosted VMs and one laptop; the reference machines of the
  performance spec are not set up.
