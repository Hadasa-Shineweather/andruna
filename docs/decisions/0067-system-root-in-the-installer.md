# 0067 - The system root in the installer

**Status:** proposed, 2026-11-29 (phase 4; the maintainer delegated the
decision and reviews it)

## Context
sysd starts servicemanager (ADR 0041) and, once servicemanager is the
context manager, andruna_inputd (ADR 0054), but only when it finds a guest
system root next to itself (`system\bin\servicemanager`, `system\lib64`,
`system\usr\keychars\Generic.kcm`) and `andruna-elf.exe` to run them with.
The installer carried neither, so an installed sysd ran without
servicemanager and the input services; only development trees had them
(`out\guest\<arch>\system-root` of `build_guest.py input`). That root also
holds the binder and input test programs and every library the stages
build, most of which the two programs do not use.

## Decision
- **Layout.** The installer ships `andruna-elf.exe` next to sysd (signed,
  like the other Rust executables) and `system\` with `bin\servicemanager`,
  `bin\andruna_inputd`, `lib64\` and `usr\keylayout`, `usr\keychars` (the
  generic key maps). This is the layout `ServiceManagerConfig::locate` and
  `InputConfig::beside` already look for; sysd's code does not change.
- **Contents.** `bin\` holds only the programs sysd starts. `lib64\` holds
  the `DT_NEEDED` closure of those programs, computed at build time with
  `llvm-readelf --needed-libs` against the system root; a missing library
  fails the build.
- **Source.** The guest farm's new `input` stage (the binder stage's
  system root plus libinput, andruna_inputd and the key maps) per
  architecture; `installer/build.ps1` takes `-SystemRoot<Arch>`,
  `ANDRUNA_SYSTEM_ROOT_<ARCH>` or `out\guest\<arch>\system-root`.
- **Symbols.** The ELF files are archived and stripped like the ART root
  (ADR 0063).
- **Updates and processes.** The installer removes `system\` before
  copying (as `art\`) and ends `andruna-elf` processes from the install
  folder together with the other Andruna processes.
- **Access.** No separate grant: the inheritable `andrunaRuntime` ACE that
  `--prepare-runtime` sets on the install folder covers `system\` and
  `andruna-elf.exe`; the e2e test checks it on the shipped files.

## Consequences
- An installed Andruna has servicemanager and the input services at every
  sysd start (the e2e test checks both run as children of the installed
  sysd).
- Each architecture's install grows by the stripped system root and
  andruna-elf (sizes in docs/plan/phase4/e2e.md); bionic and libc++ are
  shipped twice (in `art\lib64` and `system\lib64`), since the two roots
  are separate guest roots and may diverge.
- A new system program sysd starts must be added to the build's program
  list (`$SystemPrograms` in `installer/build.ps1`) to ship.
