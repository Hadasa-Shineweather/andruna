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
- **Farm downloads are shared**: fetch-guest keeps each artifact by key in
  `out/guest-dev/farm-cache` (two keys per stage) and installs another
  worktree's request from there.
- None of the new files is in a farm key (`aosp/tools/guest_dev.py` and
  `java_dev.py` are outside every stage's glue), so the farm's keys and
  outputs do not change. No new dependency.

## Measurements
See the table below (x64, the maintainer's laptop shared with other agents,
Ninja -j2).

MEASUREMENTS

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
