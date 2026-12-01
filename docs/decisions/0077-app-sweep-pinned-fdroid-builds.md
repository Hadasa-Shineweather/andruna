# 0077 - The app sweep: pinned F-Droid builds, run through sysd

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-29)

## Context
Phase 3 ends with "several pure-Java open-source apps usable end to end",
and phase 8 publishes app sweep results. The test layers name an app sweep
that runs nightly (08-build-test-ci.md). It needs a fixed set of real apps,
a way to get them that does not put third-party binaries in the
repository, and a harness that measures the product path rather than a
test double.

## Decision
- **The list** is `tests/app-sweep/apps.toml`: 10 to 15 small apps from
  F-Droid with OSI-approved licenses and no native libraries, chosen to
  cover common UI patterns. Each entry pins one build by file name, size
  and the SHA-256 from F-Droid's signed index, and records version,
  license, source repository, SDK levels, ABIs, permissions and why it is
  in the set.
- **No APK is committed.** The harness downloads each file from
  f-droid.org or an official mirror (then the archives, where F-Droid
  moves older builds) and accepts it only with the pinned SHA-256. An
  update of an app is an edit of its entry.
- **The harness** is `cargo xtask app-sweep`. It stages the runtime like an
  install (sysd, andruna-app, the ART root, `--prepare-runtime`), starts a
  sysd of its own (instance `app-sweep`, its own data root) and drives it
  over the pipe protocol (`andruna-ipc`, a Windows-only dependency of
  xtask): InspectPackage, InstallPackage, StartPackage,
  GetMissingFunctions, UninstallPackage. Progress after the start is read
  from sysd's log events (`host_hello`, `activity_resumed`, `first_frame`,
  `app_crashed`, `host_exited`). A step is "reached" only when it was
  seen; otherwise it is "failed", "not reached" with the reason, or "not
  attempted" beyond `--stage`.
- **CI** runs the install and start stages nightly and on demand
  (`.github/workflows/app-sweep.yml`); it fails when an app does not
  install and compile. The later steps are reported, not required, until
  the runtime supports them.

## Consequences
- The sweep depends on F-Droid's servers or mirrors at run time; CI caches
  the verified files by the hash of the list. A build F-Droid deletes
  from its archive has to be replaced in the list.
- No package-specific code: the harness treats every app alike, and
  nothing in shipped code knows about the list (compatibility policy,
  rule 5).
- Interaction (scripted input) is a later stage; the harness reports it as
  not reached until input scripts exist.
