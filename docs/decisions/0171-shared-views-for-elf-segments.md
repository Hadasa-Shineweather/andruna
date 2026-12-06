# 0171 - Shared file views for ELF segments and compiled code

**Status:** accepted, 2026-12-04

## Context
Every page of every guest library was private memory in every process:
the linker mapped each `PT_LOAD` segment read-write and lx made a section
view only when the mapping's address and file offset agreed modulo
64 KiB (the Windows allocation granularity), which segments linked for
4 KiB pages rarely do. Measured with `cargo xtask mem-regions` (Editor
1.98, docs/plan/memory-baseline.md): 48 MiB of library copies per
process, 33 MiB of it code, the same in the system server. Compiled app
code (odex) mapped without execute became copies when ART made it
executable, because its section had no execute access.

## Decision
- **lx: private file views have execute access.** A `MAP_PRIVATE`
  mapping of a regular file is a view of a section created with
  `PAGE_EXECUTE_WRITECOPY` from a handle opened for execute, whatever the
  mapping's protection; `mprotect(PROT_EXEC)` keeps it a view. When the
  file cannot be opened for execute the section has no execute access,
  as before (remembered per open file). Unwritten pages are the file's,
  shared with every process; written pages are the process's own
  (copy-on-write).
- **lx: `mmap_fixed_after_gap`** unmaps `[gap, addr)` and makes a fixed
  file mapping at `addr` in one step under the address-space lock, so
  that the pages before a segment in its 64 KiB block become the view's
  hidden pages.
- **Linker: segments are private file mappings** with their own
  protection from the start (code `r-x`, read-only `r--`, writable
  `rw-`, copy-on-write); `.bss` past the last file page is anonymous.
  The image base is chosen so that the read-only segments with the most
  file bytes agree with the file modulo 64 KiB; where a segment shares
  its 64 KiB block with the previous one, the part up to the next 64 KiB
  boundary is a copy and the rest a view. RELRO stays private (its pages
  are written by relocation).
- **Linker: objects found on Windows search paths are opened through
  lx**: by their guest path when a mount leads to them (named in
  `/proc/self/maps`), otherwise by handing lx the Windows file handle.
- **Guest libraries are linked with `-z max-page-size=65536`** (both
  architectures, `aosp/cmake/toolchain-android-elf.cmake`): every
  segment then agrees with the file modulo 64 KiB and every read-only
  segment is a view. The files do not grow; only their address span
  does. Apps' own libraries (4 KiB or 16 KiB alignment) get the
  fallback: code shared, the rest copied where it does not align.

## Consequences
- Measured (window, 40 s after start, farm libraries at 4 KiB
  alignment): private working set of Editor from 148.9 to 115.3 MiB,
  Notally from 151.4 to 111.9 MiB (its odex), the system server from
  100.7 to 68.2 MiB (docs/plan/memory-baseline.md). With the libraries
  linked for 64 KiB pages, guest libraries cost 3.4 MiB private per
  process instead of 15.6 (RELRO written by relocation, data, `.bss`).
- A write to a private mapping, after `mprotect`, stays in the process
  (tests: `mem::file::tests::private_writes_stay_in_their_process`,
  `image::tests::a_library_in_two_processes`).
- A guest library file cannot be truncated or replaced in place while a
  process maps it (Windows refuses), as with any lx view.
- Library address spans grow by up to 64 KiB per segment with the new
  link flag; the address space is not a constraint on x86_64 or arm64.
