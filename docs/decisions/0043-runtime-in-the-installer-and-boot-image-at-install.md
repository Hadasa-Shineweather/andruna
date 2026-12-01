# 0043 - The runtime in the installer; boot image written at install

**Status:** accepted, 2026-11-28 (with the symbol archive moved into this decision)

## Context
The installer (ADR 0017) carried the manager, sysd and the launcher. Apps
need the runtime: `andruna-app.exe`, the guest ART root (bionic, libc++,
ART, the JNI libraries ART opens, `dalvikvm`, `dex2oat`, the boot class
path jars, ICU's data) and ANGLE's DLLs (ADR 0029). The package manager
compiles apps at install with `andruna-app --compile`, which needs a boot
image; app processes run in AppContainers that can read the runtime only
through the `andrunaRuntime` capability (ADR 0036).

The x64 ART root as built is 345 MiB (with Conscrypt, BoringSSL, Bouncy
Castle and tzdata), mostly DWARF debug sections (libart.so alone is
201 MiB). The x64 boot image is 15 files, 45.4 MiB; dex2oat writes it in
1.5 to 3.3 s on the development PC (x64). It depends on the
exact runtime build and on the processor's instruction set, and the arm64
one cannot be written on the x64 build machine with today's
`andruna-app --compile-boot`.

## Decision
- **Layout** in the install folder: `andruna-app.exe` next to sysd,
  `art\` (`lib64`, `bin`, `javalib`, `icu`, and `tzdata` once built), and
  `angle\libEGL.dll`, `angle\libGLESv2.dll`. andruna-app finds `art\` next
  to itself; sysd finds both.
- **Size:** ELF files are shipped with `llvm-strip --strip-debug`: `.symtab`
  stays (andruna-linker uses it for crash reports), DWARF goes. 345 MiB
  becomes 72.8 MiB on x64.
- **Boot image at install, on the user's PC.** The installer runs
  `andruna-sysd --prepare-runtime` after copying the files. It grants the
  `andrunaRuntime` capability read and execute on the install folder
  (inheritable), then writes the boot image with `andruna-app
  --compile-boot` into `art\javalib\<isa>\`, so it inherits the grant. The
  installer removes `art\` before copying, so an update never keeps a boot
  image of the previous runtime. A failure does not fail the install: sysd
  checks at every start, grants again, and writes a missing boot image in
  the background; until then installs report the compile step as
  unavailable (apps run with the JIT).
- The build (`installer/build.ps1`) takes the ART root and ANGLE per
  architecture from the build outputs or given folders, checks that they
  are complete and for the right architecture, stages no boot image, and
  fails honestly when one is missing; `-NoRuntime` builds an installer
  without the runtime.

## Consequences
- The installer stays small enough (x64 alone: 98.8 MiB, most of it the
  self-contained manager) and has one boot image per PC, matching its
  processor, with no cross-compilation at build time.
- Installing takes a few seconds longer (the boot image), and the install
  folder grows by the image (45 MiB on x64).
- Debug symbols are not on users' PCs; crash reports carry symbol names
  from `.symtab`. Maintainer decision at acceptance: every installer build
  also produces a symbol archive (the DWARF split off with
  `llvm-objcopy --only-keep-debug`, linked by build id), kept with the
  release and never shipped, so crash reports are resolved to file and
  line numbers from the start.
- The installer and sysd share one implementation of the grant and the
  boot image step (`crates/andruna-sysd/src/runtime.rs`).

## Amendment (2026-12-01): the framework in the installer
- With the runtime, the installer also carries the Android framework
  (ADR 0024, 0051): the framework stages' files in `art\` (the jars,
  `framework-res.apk`, `andruna_app_process`, `libandroid_runtime.so` and
  the libraries it links), the system server's `andruna-services.jar` in
  `art\framework\`, and the graphics libraries (`libhwui.so` and what it
  links, ADR 0076) in `system\lib64\`. sysd finds them as it does in
  development (`framework_files`, the system root beside it) and starts
  framework packages through the system server.
- The framework's boot image extension (`art\framework\<isa>\`) is written
  at install by the same step as the boot image (`andruna-app --framework
  --compile-boot`), never shipped; a sysd that finds it missing writes it
  in the background, as for the boot image.
- `build.ps1 -NoFramework` builds the previous runtime, which refuses
  framework apps with a reason.
