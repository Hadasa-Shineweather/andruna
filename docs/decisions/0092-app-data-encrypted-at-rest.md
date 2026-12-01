# 0092 - App data encrypted at rest

**Status:** proposed, 2026-12-01

## Context
`%LOCALAPPDATA%\Andruna\data\<package>` holds each app's private data
(Android's credential-encrypted storage). The aim is that a copied disk
or profile, or another ordinary program of the same user, cannot read it
easily; administrator-level malware is out of scope (04-security.md).
Three layers were checked on the reference laptop (Windows 11 Pro, NVMe):

1. **Tighter ACLs.** The data directory already has a protected DACL
   (the user, SYSTEM, the package SID; ADR 0036). Removing the user was
   tried with eight DACLs, including conditional ACEs on the package and
   capability SIDs and an `ALL APPLICATION PACKAGES` grant: in every case
   the container was denied too, because Windows grants an AppContainer
   process access only when both its user SIDs and its package or
   capability SIDs are granted (`tests/appcontainer.rs`,
   `data_at_rest_and_what_the_user_can_still_read`). So a normal
   medium-integrity process of the same user can read and write every
   app's data; it could also start a process in a package's container or
   read a container process's memory. Windows offers no ACL that admits
   the container and excludes the user.
2. **NTFS EFS.** Contrary to the expectation, EFS works from the
   containers: a package's container creates files in an encrypted
   directory, they are encrypted (`E` in `cipher`), it reads them back,
   and another package's container is still refused by the ACL. EFS keys
   are the user's (DPAPI, from the Windows password), so the same user's
   programs read the files transparently, while a copy of the disk or
   profile is unreadable without the user's password. Windows Home does
   not offer EFS; a policy can turn it off.
3. **A file layer in andruna-lx** (per-file keys, a sysd key wrapped by
   the TPM): the only layer that covers every edition and hides data from
   programs that only read files. Its key must be in the app process,
   which the user's programs can read. It needs encrypted `mmap` with
   shared writable mappings, sparse files, truncation and crash-safe
   headers in lx.

I/O cost (`bench/data-at-rest`, release build, 3 runs each, median;
`xts` models the lx layer: XTS-AES-256 per 4 KiB block through CNG and a
64-byte header per file, without its bookkeeping):

| Mode | Seq write MiB/s | Seq read cached MiB/s | Seq read disk MiB/s | 4 KiB write + flush per 8, ops/s | 4 KiB read disk, ops/s | 4 KiB files created/s | 4 KiB files read/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| plain | 1088 | 6938 | 2053 | 9445 | 12048 | 2361 | 9605 |
| efs | 873 | 5511 | 1428 | 9049 | 11524 | 542 | 7150 |
| xts | 777 | 2703 | 1280 | 9826 | 11160 | 1423 | 8339 |

(A second run: plain 1084 / 2110 / 2176 files/s, efs 752 / 1639 / 552,
xts 546 / 1090 / 1379 for write, disk read and file creation.) EFS costs
about 20 to 30 % of sequential throughput and makes creating a file about
4 times slower (0.4 to 1.8 ms); database-style 4 KiB writes with flushes
are within noise. The lx layer costs about as much, more for cached reads
(no plaintext page cache).

## Decision
- **EFS on app data.** sysd marks `data\` encrypted at start, and each
  `data\<package>` when it creates or re-secures it (install, update,
  reinstall over kept data), first encrypting what is already in it.
  Directories made before this change are encrypted at the next sysd
  start, while their apps are not running. Files the app creates are
  then encrypted by NTFS as they are written. Nothing is asked of the
  user and nothing in Windows is changed beyond these directories.
- **Where Windows has no EFS** (Home, a policy, a file system without
  it), data stays unencrypted, the package still installs, and
  Diagnostics says why (`app_data=not_encrypted` with the reason).
- **ACLs stay as ADR 0036** made them: they are already the tightest
  that keeps the container working, which the test now checks.
- **Secrets belong in the keystore** (ADR 0091): keys there are bound to
  the TPM and are not readable from any file, on every edition.
- **No lx file layer now.** It costs as much I/O as EFS, does not stop a
  program of the same user (the key is in the app's memory), and needs
  substantial lx work. It is the option to revisit for Windows Home.

## Consequences
- A stolen or copied disk, or a profile copied to another PC, does not
  reveal app data without the user's Windows password; tested on the real
  file system with a container process.
- Not protected: programs running as the same user (they read app data
  as the user can), administrators, and Windows Home installations.
  Users are told so plainly (privacy page, Diagnostics).
- If an administrator resets the user's password (rather than the user
  changing it), Windows can no longer decrypt EFS files: app data is
  lost unless the user backed up the EFS key, which Windows offers the
  first time EFS is used. The same holds for DPAPI-protected secrets.
- File creation in app data is slower (measured above); apps that write
  many small cache files feel it most.
