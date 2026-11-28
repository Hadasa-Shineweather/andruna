# Guest build farm

The farm builds the guest stages once in CI and hands them to every other
workflow, to agents and to the maintainer as artifacts. Design and trust
model: [ADR 0059](../decisions/0059-guest-build-farm.md). Code:
`.github/workflows/guest-farm.yml` (plan, waves, summary),
`.github/workflows/guest-farm-stage.yml` (one leg: one stage, one
architecture), `xtask/src/farm.rs` (stage table, input keys, build
recipes) and `xtask/src/farm_runs.rs` (plan, reuse, summary,
`fetch-guest`).

## Stages

| Stage | Arch | Wave | Built from | Output |
| --- | --- | --- | --- | --- |
| angle | x64, arm64 | 0 | - | `out/angle/<arch>/bin` (libEGL.dll, libGLESv2.dll) |
| sysroot | x64, arm64 | 1 | - | `out/guest/<arch>/sysroot`, `libcxx-install`, `builtins` |
| java | any | 1 | - | `out/s1/java` (boot class path jars, classes, S1 test dex files) |
| host | x64, arm64 | 1 | - | `out/host/<arch>/bin` (aidl.exe) |
| tests | x64, arm64 | 2 | sysroot | `out/guest/<arch>/aosp`, `out/guest/<arch>/tests` |
| art | x64, arm64 | 2 | sysroot, java | `out/guest/<arch>/art-root` |
| binder | x64, arm64 | 2 | sysroot, host (x64) | `out/guest/<arch>/system-root`, `out/guest/<arch>/binder` |
| input | x64, arm64 | 2 | sysroot, host (x64) | `out/guest/<arch>/system-root` (the binder stage's, with libinput, andruna_inputd, the input test programs and the key maps), `out/guest/<arch>/input` |
| gles | x64, arm64 | 2 | sysroot | `out/gles/<arch>/guest` (andruna-gles's guest stubs and test programs) |
| hwui | x64, arm64 | 2 | sysroot | `out/guest/<arch>/hwui/out` |
| libcore-tests | any | 2 | java | `out/libcore-tests` |
| framework-java | any | 2 | java, host (x64) | `out/framework` (the framework jars, framework-res.apk, their classes jars, boot-module, report.json), `out/framework-tests/frameworkbasics.dex` |
| boot-image | x64, arm64 | 3 | art | `out/guest/<arch>/art-root/javalib/<isa>` |
| framework | x64, arm64 | 3 | sysroot, art, host (x64), framework-java | the ART root's `framework` directory, `bin/andruna_app_process` and the framework's libraries in `lib64` (docs/plan/phase2/framework-build.md); fetch it after art, whose tree replaces the ART root |

Every leg runs on windows-latest (arm64 is cross-built) except the arm64
boot image, which runs dex2oat under andruna-app on windows-11-arm. A leg
whose key an earlier run already built runs on ubuntu-latest and only copies
that run's artifact.

Each leg uploads `guest-<stage>-<arch>` (files at their repository-relative
paths plus `out/farm/manifests/<stage>-<arch>.json`) and a small marker
`farm-key-<stage>-<arch>-<key>` that holds the manifest alone. Artifacts are
kept 30 days.

## Timings and sizes

Full build of every stage: run 46192899464 for angle, java, host and
libcore-tests, run 46196944158 for the rest (both on 2026-11-28; the second
rebuilt sysroot and everything built from it after its recipe changed, and
reused the other four). "Size" is the uncompressed size from the manifest,
"artifact" the compressed zip GitHub stores.

| Stage | Arch | Leg | Size | Artifact |
| --- | --- | --- | --- | --- |
| angle | x64 | 9m28s | 10.2 MB | 3.2 MB |
| angle | arm64 | 5m58s | 9.1 MB | 2.9 MB |
| sysroot | x64 | 3m35s (build 1m15s) | 59.3 MB | 16.1 MB |
| sysroot | arm64 | 4m27s (build 1m29s) | 62.0 MB | 16.2 MB |
| java | any | 4m52s | 65.2 MB | 28.3 MB |
| host | x64 | 3m07s | 4.8 MB | 1.6 MB |
| host | arm64 | 3m13s | 4.5 MB | 1.5 MB |
| tests | x64 | 4m34s (build 1m48s) | 98.6 MB | 21.9 MB |
| tests | arm64 | 5m23s (build 2m26s) | 106.3 MB | 22.5 MB |
| art | x64 | 17m31s (build 14m19s) | 361.3 MB | 109.3 MB |
| art | arm64 | 24m06s (build 20m39s) | 385.3 MB | 111.8 MB |
| binder | x64 | 4m15s (build 0m56s) | 71.5 MB | 20.1 MB |
| binder | arm64 | 4m38s (build 1m16s) | 73.8 MB | 20.1 MB |
| hwui | x64 | 16m32s (build 12m20s) | 121.0 MB | 41.6 MB |
| hwui | arm64 | 11m24s (build 8m09s) | 122.5 MB | 41.1 MB |
| libcore-tests | any | 3m43s | 3.0 MB | 1.8 MB |
| boot-image | x64 | 2m56s (build 1m45s) | 47.6 MB | 17.9 MB |
| boot-image | arm64 | 3m18s (build 1m52s) | 42.9 MB | 16.8 MB |

"Leg" is the whole job (checkout, toolchains, source restore, dependency
download, build, upload); "build" is the build step alone as the manifest
records it. Build times vary between runs on the same inputs: the run
before (46193757966) built art in 10m12s (x64) and 14m25s (arm64).
Run 46196944158 took 33 minutes end to end: plan and source lookup about
45 seconds, then the critical path sysroot (arm64), art (arm64) and
boot-image. A leg that reuses an earlier artifact takes 6 to 21 seconds,
so a commit that changes no stage's inputs finishes the whole farm in about
2 minutes.

All artifacts of one run together are about 0.5 GB compressed. They count
toward the account's artifact storage, not toward the 10 GB cache.

## Cache use

The farm caches only sources and toolchains, never build outputs:

| Cache | Size | Key |
| --- | --- | --- |
| `aosp-all-<hash of aosp.lock>` | 3.0 GB | pristine AOSP checkouts, shared with the other workflows |
| `llvm-mingw-<os arch>-<hash>` | 0.15 GB each (X64, ARM64) | the cross toolchain |
| `llvm-project-<tag>-v1` | 0.05 GB | compiler-rt and libc++ sources |

GitHub scopes caches by branch: a branch reads main's entries, and the
farm saves `aosp-all` only when the lookup misses, so a branch run adds
nothing when main has the entry. On 2026-11-28, after the farm runs on its
branch, the repository used 8.4 GB of its 10 GB in 14 entries, none of
them farm build outputs. The per-workflow guest caches are gone: art-arm64,
libcore-tests and hwui (0.6 to 0.7 GB each, per architecture) take the farm
outputs instead, and since 2026-11-29 so does the Installer workflow (its
`art-guest-x64` and `art-guest-arm64`, about 0.6 GB each, and
`angle-build-<arch>`) and art-arm64's remaining
`art-guest-arm64-v2` (about 0.6 GB) and `conformance-guest-x64` caches.
That frees at least 1.8 GB of the 10 GB for the source caches of other
branches; none of these keys is written any more, so GitHub evicts the old
entries (on 2026-11-29 none of them was left in the cache list, which held
9 entries: `aosp-all` of two branches, 3.3 GB each, the toolchains and the
GLES workflow's cargo caches).

## Fetching

```
cargo xtask fetch-guest                        # art for the host arch, with sysroot and java
cargo xtask fetch-guest --stage hwui --arch arm64
cargo xtask fetch-guest --stage all
cargo xtask fetch-guest --run <id>             # or --branch <name>, --commit <rev>
cargo xtask fetch-guest --dry-run              # show what would be downloaded
```

By default it looks for an artifact with the same input key as HEAD, else
as the merge base with origin/main (with a warning, since HEAD's inputs
differ). It needs `gh` (logged in), downloads into `out/.farm-download`,
verifies every file against the manifest (size and SHA-256, no missing or
extra files) and only then replaces the stage's output directories in
`out/`. A stage that is already installed with the same key is skipped.
When nothing matches it fails instead of falling back to a local build;
run the farm on the branch (`gh workflow run guest-farm.yml --ref
<branch>`) and fetch again.

The default fetch (art, sysroot and java for x64) downloads about
155 MB and installs about 485 MB. On the maintainer's laptop on
2026-11-28 it took 329 s for java (7886 files), 115 s for sysroot and
255 s for art, most of it in the download.

## Known issues

- **Queued runs in the concurrency group.** The farm's group is
  `guest-farm-<workflow>-<ref>` with `cancel-in-progress: false`, so a
  running farm is never cancelled by a newer push. GitHub keeps at most one
  run pending per group, though: when a third run arrives while one runs
  and one waits, the waiting one is cancelled (seen as run 46194135899,
  cancelled after 37 seconds when a re-run of 46193757966 entered the
  group). On main this means that during a burst of pushes the
  intermediate commits get no farm run of their own; the newest one always
  runs, and since keys address inputs, not commits, its artifacts serve
  every commit with the same inputs. `fetch-guest` for an intermediate
  commit finds them by key; only a commit whose inputs differ from both its
  neighbours has nothing to fetch until the farm runs again.
- **Consumers are not affected by that.** A workflow that calls the farm
  (`workflow_call`: art-arm64, gles, hwui, installer, libcore-tests) evaluates the
  group with its own workflow name, so its farm run is in a separate group
  from the farm's own push runs and from the other consumers. Each consumer
  also has its own top-level group with `cancel-in-progress: true`, which
  already replaces an older consumer run as a whole. Consumers on the same
  commit as a farm push run do build a stage twice only when both start
  before either has uploaded its marker; otherwise they reuse. art-arm64
  calls the farm twice (arm64 stages, then the x64 tests stage); the
  second call `needs` the first, since both are in the same group.
- **input and binder share `system-root`.** The input stage's system root
  is a superset of the binder stage's. `fetch-guest` installs stages in
  table order, so fetching both leaves input's; a later fetch of binder
  alone replaces it with the smaller one. A workflow downloads one of the
  two, never both into the same folder.
- **Dot files.** `actions/upload-artifact` leaves out hidden files unless
  told otherwise. The farm uploads them (`include-hidden-files`), because
  manifests list every file; the sysroot has `usr/include/.clang-format`.
  Sysroot artifacts made before recipe 2 lack it and fail verification in
  `fetch-guest`.
- **workflow_dispatch** of the farm on a branch works only once the
  workflow is on main.
