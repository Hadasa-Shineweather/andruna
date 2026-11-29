# Phase 4: symbol archive and symbolized crash reports

Owner: `installer/build.ps1`, `xtask/src/symbols.rs`,
`crates/andruna-linker/src/debug.rs`. Decisions:
[ADR 0043](../../decisions/0043-runtime-in-the-installer-and-boot-image-at-install.md)
(the maintainer's decision at acceptance: a symbol archive for every
installer build) and
[ADR 0063](../../decisions/0063-symbol-archive-and-crash-frame-format.md)
(layout and report format).

## Goals and status

| Goal | Status |
| --- | --- |
| Every installer build writes a symbol archive per architecture, never in the installer | Done: `out\symbols\Andruna-<version>-symbols-<arch>.zip`; the build fails if a `.debug` or `.pdb` file is in a staging folder |
| DWARF of every shipped guest ELF split off by build id | Done: `llvm-objcopy --only-keep-debug`, then `llvm-strip --strip-debug` on the staged copy; the build id is checked to be unchanged |
| Guest links carry a build id | `--build-id=sha1` in `aosp/cmake/toolchain-android-elf.cmake` (ART root) and in andruna-gles's stub build |
| Debug information of our PE binaries and ANGLE | Rust executables (release: line tables) and ANGLE (now line tables and `--build-id` in release) copied by CodeView id; the Manager's PDBs |
| Manifest | `manifest.tsv`: kind, id, shipped size, debug size, installed path, archive path |
| CI uploads the archive | `.github/workflows/installer.yml`, artifact `symbols` |
| Crash reports name module path, build id and offset per frame | Done (andruna-linker) |
| `cargo xtask symbolize` | Done: function, file and line per frame (inlined frames too), and why for unresolved frames |
| Test: strip, archive, crash, file:line | `xtask` test `a_real_guest_crash_is_symbolized` (runs in CI's `cargo test --workspace`) |

## Crash report frames

andruna-linker writes, on a fatal fault in guest code:

```text
[andruna-linker] guest fault 0xc0000005 at 0x18b40ec038c crash+0x38c (crash_here+0xc)
[andruna-linker]   read from address 0x0
[andruna-linker]   #0 0x18b40ec038c crash+0x38c (crash_here+0xc) build-id=e4d5008f2b0ea519fba403de4744a62ae5381356 path=C:\...\bin\crash
[andruna-linker]   #1 0x18b40ec03b5 crash+0x3b5 (outer+0x15) build-id=e4d5008f2b0ea519fba403de4744a62ae5381356 path=C:\...\bin\crash
[andruna-linker]   #2 0x18b40ec03e4 crash+0x3e4 (main+0x24) build-id=e4d5008f2b0ea519fba403de4744a62ae5381356 path=C:\...\bin\crash
[andruna-linker]   #3 0x7ff6af2efb3a host andruna-elf.exe+0xfb3a pdb-id=8760C9BE41D3BD4A4C4C44205044422E1 path=C:\...\andruna-elf.exe
[andruna-linker]   #4 0x18b40c8a3f0 (host)
```

The offset of a guest frame is the ELF virtual address (what
`llvm-symbolizer` takes for the debug file); the offset of a host frame is
the RVA. The symbol in parentheses is the nearest `.symtab` symbol, which
the shipped files keep. sysd's log carries these lines (the app's
output, and the first lines in `app_crashed`'s summary), and so does a
problem report from the Manager.

## Archive

| Path | Content |
| --- | --- |
| `.build-id/<xx>/<rest>.debug` | DWARF of a guest ELF file (`llvm-objcopy --only-keep-debug`) |
| `elf/<installed path>.debug` | the same for an ELF file without build id (a warning at build time) |
| `pe/<name>/<CodeView id>/<name>` | a PE image of ours with its DWARF |
| `dotnet/<installed path>` | the Manager's PDBs |
| `manifest.tsv` | one row per staged file: `kind id size debug_size installed archived` |

Files without debug information (Java archives are not listed; ELF or PE
files built without DWARF, such as signed ANGLE DLLs from a release
machine) get a row with archive path `-`, so a report can say the build
had none rather than that the archive is incomplete.

## Using it

```text
cargo xtask symbolize <stderr.txt | sysd.log | problem-report.zip> [--symbols <zip-or-dir>]...
```

Without `--symbols` it uses every `out\symbols\*.zip`. Archives are
extracted once into `out\symbols\extracted\`. Output for the report above:

```text
guest fault 0xc0000005 at 0x18b40ec038c crash+0x38c (crash_here+0xc)
  #0 crash+0x38c (crash_here+0xc)
      crash_here at C:/.../crash.c:2:12
  #1 crash+0x3b5 (outer+0x15)
      outer at C:/.../crash.c:6:12
  #2 crash+0x3e4 (main+0x24)
      main at C:/.../crash.c:11:12
  #3 host andruna-elf.exe+0xfb3a
      andruna_linker::process::start::h54374432397688fa at C:\...\crates\andruna-linker\src/process.rs:340:14
      inlined into andruna_linker::process::main_thread::h800c6cf092a6bbaa at C:\...\crates\andruna-linker\src/process.rs:267:15
      (from the file named in the report)
  #4 0x18b40c8a3f0 (host)
      not resolved: the address is in no module the report names
```

Unresolved frames say why: no archive given, the id is not in the
archives, the file is archived without debug information, or
llvm-symbolizer found nothing at the address. A frame whose id is in no
archive resolves from the file named in the report when that file is on
this machine with the same id and DWARF (a developer's build), and says
so. Reports written before this change carry no ids; their frames are
matched by file name when exactly one archived file has it, and say so.

For return addresses (every frame but `#0`) the byte before is looked up,
so the line is the call's.

`cargo xtask symbols add --dir <dir> --root <stage> [--strip] <file>...`
and `cargo xtask symbols pack --dir <dir> --out <zip>` are what
`installer/build.ps1` runs; they work on any staged folder.

## Verification

- `xtask` tests (`cargo test -p xtask --target x86_64-pc-windows-gnullvm
  symbols`, 9 tests): report parsing (current and older format, sysd's
  logfmt lines, a crash seen twice in a problem report), llvm-symbolizer
  output, manifest rows, build id notes; an ELF built with DWARF archived,
  stripped and resolved from a report; and a real crash:
  `a_real_guest_crash_is_symbolized` builds a small guest program with
  DWARF, archives and strips it, runs the stripped program with
  andruna-elf until it faults, and checks that the report resolves to
  `crash.c:2`, `:6` and `:11`. CI sets `ANDRUNA_REQUIRE_LLVM_MINGW`, so a
  missing toolchain or andruna-elf fails instead of skipping.
- andruna-linker unit tests: build id note parsing, the CodeView id of a
  PE image, and host frames of the running test.
- A PE image (a DLL built like ANGLE, line tables and `--build-id`)
  archived, stripped (43 520 to 11 264 bytes) and its host frame resolved
  to file and line with `cargo xtask symbolize`.

## Sizes

From the Installer workflow (artifact `symbols`), with the system root in
the installer (ADR 0067):

| | x64 | arm64 |
| --- | ---: | ---: |
| `Andruna-0.1.0-symbols-<arch>.zip`, run 46233322584 (branch head 167b7f4) | 102.6 MiB | 104.6 MiB |
| The same, run 46203854723 (before the rebase on lx round 4) | 102.8 MiB | 103.8 MiB |
| Uncompressed (run 46203854723) | 376.0 MiB | 400.5 MiB |
| Files in `manifest.tsv` (all archived, none without a build id) | 56 | 56 |
| Staged folder the archive belongs to (run 46233322584) | 312.2 MiB | 330.1 MiB |
| ART root as built / staged | 344.5 / 72.8 MiB | 367.5 / 74.8 MiB |
| System root staged | 6.0 MiB | 6.3 MiB |

The `symbols` artifact of run 46233322584 is 206.0 MiB as GitHub stores
it. The installer of the same run (both architectures, unsigned) is
184.8 MiB, so the two archives together are a little larger than the
installer. The local signed build of the same inputs gave 102.6 and
104.7 MiB (`C:\dev\andruna\out\symbols`).

## Limits

- The walk follows frame pointers. Guest code built with Android's
  defaults omits the frame record in leaf functions, so the caller of a
  faulting leaf function is missing from the report (the test builds with
  `-mno-omit-leaf-frame-pointer`). JIT and AOT-compiled Java frames (the
  boot image is written on the user's PC) are not in any archive and show
  as `(host)` or as an object without debug information.
- The Manager's PDBs are archived for .NET crash dumps; its crashes do not
  go through andruna-linker's report.
