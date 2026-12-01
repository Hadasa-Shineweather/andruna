# 0103 - A local inner loop beside the farm

**Status:** proposed, 2026-12-01

## Context
Since [ADR 0059](0059-guest-build-farm.md) every guest stage comes from the
farm. That keeps builds reproducible and the laptop's memory free, but a
one-file change to a native library or to framework.jar costs a farm round
trip (10 to 45 minutes), then a fetch, staging, a boot image extension
compile and, for Java, a full framework.jar build. `guest-check` (ADR 0059
amendment) only compiles the changed translation units; it does not link or
install anything a test can run. Agents spent most of their time waiting.
Each worktree also downloaded the same artifacts and kept its own full AOSP
checkout (several GB each, on a disk with about 36 GB free).

## Decision
- **`cargo xtask guest-dev <stage>`** (framework, hwui, binder, input, art,
  tests) builds the stage in a persistent development root shared by every
  worktree, `out/guest-dev/<arch>` of the main checkout. The root holds a
  copy of the stage's farm-key glue and inputs from the calling worktree,
  the farm outputs of the stages it is built from (from their manifests)
  and the stage's CMake build directories. The AOSP projects are one shared
  shallow checkout (`out/guest-dev/aosp`) patched with the worktree's
  patches. Every copy is by content and keeps the time stamp of an
  unchanged file, also across a reset and re-patch, so Ninja rebuilds only
  what differs from the last build from any worktree. The farm's build
  steps run unchanged (`aosp/tools/guest_dev.py` only skips an unchanged
  CMake configure). Outputs are copied into the worktree's `out/`; files
  that differ from the farm's are recorded as local overrides
  (`out/farm/local`). One guest-dev runs at a time (a lock file).
- **`guest-dev framework-java`** compiles only the changed Java sources
  against the farm's classes jars and replaces their classes in a copy of
  the farm's jars (`aosp/tools/java_dev.py`), with build.py's
  absent-module rewrite and repair rounds; only changed jars are dexed.
  **`guest-dev services`** rebuilds andruna-services.jar only when its
  inputs' hash changed.
- **The framework boot image extension is optional in development.**
  andruna-app already runs the framework from its jars (interpreter and
  JIT) when the extension is absent; guest-dev removes a stale one and
  `stage-dev --boot-ext` compiles it on request. The product path
  (installer, sysd) is unchanged.
- **`cargo xtask stage-dev`** fetches the test stages from the farm
  (skipping those with local overrides), puts the overrides back, stages
  the services jar, removes a stale extension and prints what is local.
- **Farm outputs and AOSP sources are shared between worktrees.**
  fetch-guest first looks for the wanted key in the other worktrees of the
  repository and copies those files when every one still matches the
  manifest (size and SHA-256), then in `out/guest-dev/farm-cache`, where it
  keeps what it downloads (two keys per stage); only then does it download.
  The shared AOSP checkout clones a missing project from another
  worktree's checkout at the locked commit (a local clone, objects shared)
  before going to the remote, and the SDK build-tools archive is copied
  the same way (build_boot.py checks its SHA-256).
- None of the new files is in a farm key (`aosp/tools/guest_dev.py` and
  `java_dev.py` are outside every stage's glue), so the farm's keys and
  outputs do not change. No new dependency.

## Measurements
See the table below (x64, the maintainer's laptop shared with other agents,
Ninja -j2).

| Step | Before (farm path) | With this ADR |
| --- | --- | --- |
| Farm outputs for framework, hwui, input, gles, boot-image (840 MB) into a fresh worktree | download; at the 60 KB/s the network gave that evening, 65 MB took 1059 s (hours for all) | 71 s, copied from other worktrees and verified against the manifests |
| framework natives, first `guest-dev` on the machine | - | 418 s (AOSP from other worktrees' checkouts 234 s, seed 41 s, full build -j3 143 s), peak 1.2 GB |
| framework natives, nothing changed | - | 3.2 s |
| framework natives, one `.cpp` changed, edit to installed | farm stage 187 s of build in a farm run (plus queueing, fetch and staging) | 4.5 s (compile, relink libandroid_runtime.so and andruna_app_process), peak 0.1 GB |
| framework natives, a frameworks/base patch reapplied (as after switching worktrees) | - | 11 s; 16 of 17 patched files keep their time stamp |
| hwui, first `guest-dev` on the machine | - | 1407 s, -j2 (2714 build steps; sources and farm outputs already in place), peak 1.2 GB |
| hwui, one `.cpp` changed | farm stage 1326 s of build | 53 to 70 s for a HWUI source (compile, relink and strip libhwui.so and hwui_scene), peak 0.8 GB |
| framework.jar, one source changed | `aosp/framework/build.py`: 688 s (javac 343 s), farm stage 716 s | 20 s (javac 1.3 s, dex 15 s); the first run 79 s (per-class dex cache) |
| andruna-services.jar | 17 s every time | 17 s when an input changed, 0.1 s otherwise |
| Framework boot image extension after a jar change | compiled again (`--framework --compile-boot`) | not compiled: 0 s; on request 5 to 6 s |

The extension's effect, headless test (test APK to onResume with the system
server, then a second start), four runs each after a warm-up round:

| | Start to onResume | Second start to onResume |
| --- | --- | --- |
| With the extension | 0.96 to 1.66 s (median 1.15 s) | 0.41 to 0.46 s |
| Without (jars, interpreter and JIT) | 1.45 to 1.99 s (median 1.84 s) | 0.66 to 0.71 s |

So the extension saves about 0.6 s per cold start and 0.25 s per warm one;
compiling it costs 5 to 6 s. A test run that starts the framework a few
times is faster with it (`stage-dev --boot-ext`); a quick check of one
change is not worse without it.

## Consequences
- A one-file native change goes from a farm round trip to an incremental
  local build and link; a framework Java change from a full framework.jar
  build to one javac and one d8.
- The first guest-dev of a stage on a machine builds the whole stage once
  (the time above); it is shared by every worktree afterwards.
- Local outputs are not what merges. A branch still runs the farm before
  merging, and a test result from local overrides must say so (`stage-dev`
  prints them).
- The class-level jar patch does not recompile dependent classes and does
  not regenerate sources; such changes need the farm.
- Worktrees on different branches share the development tree; switching
  rebuilds what differs between them, and one waits while another builds.
