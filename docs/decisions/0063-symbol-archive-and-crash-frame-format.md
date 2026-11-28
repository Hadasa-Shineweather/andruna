# 0063 - Symbol archive layout and the crash report frame format

**Status:** proposed, 2026-11-29 (phase 4; carries out the maintainer's
decision at the acceptance of ADR 0043; the maintainer reviews it)

## Context
ADR 0043 ships guest ELF files without DWARF (`.symtab` stays) and, by the
maintainer's decision, every installer build also produces a symbol
archive so crash reports resolve to files and lines. A report must name
enough to find the right debug information for the exact build, and the
archive needs a stable layout that tools and people can read without
Andruna's code.

## Decision
- **Frames.** Every frame of andruna-linker's crash report (standard
  error, and so sysd's log and problem reports) names its module, the
  offset in it, the module's id and its path:
  `#<n> <addr> <object>+<off> [(<symbol>+<off>)] build-id=<hex> path=<file>`
  for guest ELF objects (GNU build id, `none` without one),
  `#<n> <addr> host <image>+<rva> pdb-id=<id> path=<file>` for host PE
  images (the CodeView GUID and age as the Windows symbol store writes
  them), `#<n> <addr> (host)` otherwise. Frame `#0` is the faulting
  instruction; the rest come from the frame-pointer walk.
- **Build ids.** Every guest link passes `--build-id=sha1` (the
  toolchain file, andruna-gles's stub build). ANGLE links with
  `--build-id` and keeps line tables in release builds; Rust release
  builds already keep line tables and a CodeView record.
- **Archive.** One zip per architecture,
  `Andruna-<version>-symbols-<arch>.zip`, written by `installer/build.ps1`
  with `cargo xtask symbols`: guest DWARF split off with
  `llvm-objcopy --only-keep-debug` at `.build-id/<xx>/<rest>.debug` (the
  layout debuggers know), PE images with their DWARF at
  `pe/<name>/<CodeView id>/<name>`, the Manager's PDBs at `dotnet/<path>`,
  and `manifest.tsv` (kind, id, shipped size, debug size, installed path,
  archive path or `-`) for every staged file. Never in the installer.
- **Stripping.** Staged ELF files and unsigned PE images are stripped
  after archiving (`llvm-strip --strip-debug`); signed PE images (the Rust
  executables, signed by `cargo xtask sign` before staging) ship as built,
  since stripping breaks a signature.
- **Resolving.** `cargo xtask symbolize` matches frames by id, falls back
  to a local file with that id (a developer's build) and, for reports
  without ids, to an unambiguous file name, saying so; frames it cannot
  resolve say why.

## Consequences
- Report lines are longer (a path per frame); sysd's crash summary keeps
  the first lines as before.
- The archive must be kept for every build that reaches users; a report
  from a build without one resolves only to `.symtab` symbols.
- The frame-pointer walk misses the caller of a function that keeps no
  frame record (leaf functions by default); the archive does not change
  that.
- ANGLE builds take longer and their build outputs grow by the line
  tables; the shipped DLLs do not.
