# 0066 - Shared memory on pagefile-backed sections

**Status:** proposed, 2026-11-29 (lx round 4; the maintainer delegated
the decision and reviews it)

## Context
Android shares memory between processes through `memfd_create` (bionic,
libcutils' `ashmem_create_region` when the kernel has memfd) and the
ashmem device (`/dev/ashmem`), and passes the descriptor over binder.
The framework's `ApplicationSharedMemory`, `SharedMemory`, `CursorWindow`
and graphics buffers depend on it. lx had neither, and shared anonymous
mappings failed with `ENOSYS`. Andruna has no `fork`, so memory is shared
only between processes that receive a handle.

## Decision
- A shared memory object (`memfd`, ashmem, a shared anonymous mapping) is
  an lx object (`crate::shm`) whose bytes live in an unnamed
  pagefile-backed section (`CreateFileMappingW(INVALID_HANDLE_VALUE)`),
  made when the object first needs storage, at its size then. `read`,
  `write` and `ftruncate` use the section; `mmap` maps views of it through
  lx's file mapping code, so every mapping is coherent.
- Binder passes such a descriptor as its section handle, duplicated into
  the receiver by the broker as it does file handles; the receiving
  device recognizes a section and installs a shared memory object for it.
  A write-sealed object is passed as a read-only section handle.
- `/dev/ashmem` is lx's own device. The ashmem requests are answered on
  memfd descriptors too, as newer Linux kernels do. Newer libcutils opens
  `/dev/ashmem<boot_id>` with the id of `/proc/sys/kernel/random/boot_id`;
  lx serves that name too. The boot id is a UUID derived from Windows'
  boot time (`SystemTimeOfDayInformation`), so every process sees the same
  one until the next boot (setting the system clock changes it), where
  Linux draws it at random once per boot.
- A section has a fixed size. While an object is neither mapped nor
  passed, a size change replaces its section (contents kept). Once mapped
  or passed it can shrink and grow back, but not grow past its section
  (`EBUSY`).

## Consequences
- Shared memory counts against the Windows commit limit when created, not
  when touched (Linux's tmpfs pages are allocated on first touch);
  failure is `ENOSPC`.
- No file system space or temporary files are used, and the pages are
  freed when the last handle and view go.
- Growing a mapped or passed memfd fails where Linux succeeds. Android
  sizes its regions once, before mapping; if an application needs growth,
  sections created with `SEC_RESERVE` and a larger maximum are the next
  step.
- ashmem never purges unpinned pages; a receiver learns an object's size
  (rounded to pages) but not its name or exact seals.
