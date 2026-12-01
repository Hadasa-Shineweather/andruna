# 0059 - Guest build farm in CI, addressed by input keys

**Status:** accepted, 2026-11-29
and reviews it)

## Context
The guest stages of `aosp/tools/build_guest.py` (sysroot, ART root, bionic
and libbase tests, binder, Skia and HWUI), ANGLE, the AIDL host compiler,
the boot class path and the libcore test jar take from minutes to hours to
build and need several GB of memory per compiler job. Agents built them on
the maintainer's 32 GB laptop, often several at once, which ran out of
memory, and copied ART roots between worktrees by hand. Several workflows
(art-arm64, libcore-tests, hwui) also built the same stages again, each with
its own cache entry of 0.6 to 0.7 GB, while the repository's 10 GB cache was
already full (the shared AOSP source cache alone is 2.9 GB).

## Decision
- **A farm workflow** (`.github/workflows/guest-farm.yml`) builds every
  stage, per architecture, as its own job (a leg of
  `guest-farm-stage.yml`): on every push to main, on demand
  (`workflow_dispatch`, any branch) and for workflows that call it
  (`workflow_call` with the stages and architectures they need). arm64 is
  cross-built on windows-latest; only the arm64 boot image, which runs
  dex2oat, runs on windows-11-arm. Independent stages run in parallel
  (waves: ANGLE; sysroot, java, host; tests, art, binder, hwui,
  libcore-tests; boot-image).
- **Input keys.** `xtask/src/farm.rs` lists per stage the aosp.lock
  projects it uses, its own inputs and the stages it is built from. Its key
  is a SHA-256 over the committed blob ids (`git ls-tree`) of those inputs,
  the project lock entries and their `patches/`, the build glue in `aosp/`
  (all of it except documentation and, for guest stages, `angle/` and
  `host/`), the fetch and toolchain code, the stage's table entry, a recipe
  version and the keys of its dependencies. CI checks out only the listed
  projects for a stage (`farm-prepare` moves the others aside), so a stage
  that starts using an unlisted project fails instead of being keyed wrong.
- **Outputs are artifacts, not caches.** Each leg uploads
  `guest-<stage>-<arch>` (`any` for architecture-independent stages): the
  output files at their repository-relative paths, exactly where
  build_guest.py puts them, and a manifest (`out/farm/manifests`: commit,
  key, run, build time, every file with size and SHA-256). A second, small
  artifact `farm-key-<stage>-<arch>-<key>` holds the manifest alone. A
  later run whose key matches finds it by name through the GitHub API and
  copies the artifact into its own run on an ubuntu runner instead of
  building. The farm caches only sources and toolchains (the shared
  `aosp-all-*` source cache, llvm-mingw, llvm-project); no build output is
  cached. Artifacts are kept 30 days.
- **Fetching.** `cargo xtask fetch-guest` finds a run by key (HEAD, else the
  merge base with origin/main), by run id, branch or commit, downloads with
  `gh`, verifies the manifest and installs the files into `out/`. It
  refuses when no artifact matches. Agents fetch stages instead of building
  them (AGENTS.md).
- **Trust.** Only artifacts of runs whose head repository is this
  repository count, so a pull request from a fork cannot plant outputs.
- **New dependency:** `serde_json` (MIT or Apache-2.0, already in
  Cargo.lock through andruna-pkg) in xtask, for the manifests and the
  GitHub API.

## Consequences
- A stage is built once per distinct key; commits that do not touch its
  inputs reuse it in about a minute. Agents and the maintainer download
  hundreds of MB instead of building for an hour.
- Hashing all of `aosp/` is coarse: a change to any guest glue file
  rebuilds every guest stage. That is chosen over finer lists that could go
  stale silently. (Replaced by the amendment of 2026-12-01.)
- Changing a stage's build commands (in farm.rs or guest-farm-stage.yml)
  needs a bump of its `recipe`, or the old outputs are reused.
- A branch that changes a stage's inputs gets no matching artifact until
  the farm runs on it (`gh workflow run guest-farm.yml --ref <branch>`).
- workflow_dispatch works once the farm workflow is on main.

## Amendment of 2026-12-01: glue lists per stage, checked in CI

Hashing all of `aosp/` made every change to the framework's natives
(`aosp/modules/framework_natives.cmake`, `sqlite.cmake`, `aosp/guest/jni`)
rebuild the sysroot, host, art, tests, binder, input and hwui stages too:
run 46640044570 rebuilt art (24 minutes) and sysroot and host for a one-file
change to `sqlite.cmake`.

- Each stage now lists its glue (`Stage::glue` in `xtask/src/farm.rs`):
  the files and directories of `aosp/` it reads. Only those are hashed into
  its key. The lists are built from shared sets (`guest_glue!`,
  `layers_glue!`, `art_glue!`); leaf stages (framework, hwui) take
  `aosp/guest` as a whole.
- The lists cannot go stale silently. In CI, `farm-prepare` deletes every
  committed file of `aosp/` that the stage does not list (documentation and
  the lock stay), so a CMake `include`, a source, a Python import or a
  script that reads an unlisted file fails. After the build, `farm-build`
  reads every CMake build directory of the stage: `build.ninja` (the CMake
  files read at configure time, sources, include directories, forced
  includes, custom commands) and `ninja -t deps` (every header each object
  included), and fails when any repository file outside the stage's glue,
  `inputs` and the common inputs is named. An include directory that was
  pruned would otherwise let the compiler fall back to another header.
- `cargo xtask guest-check` runs the same read check on its local build.
