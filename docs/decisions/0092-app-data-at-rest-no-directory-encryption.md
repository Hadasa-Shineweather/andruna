# 0092 - App data at rest: no directory encryption

**Status:** accepted (maintainer decision), 2026-12-01

## Context
`%LOCALAPPDATA%\Andruna\data\<package>` holds each app's private data.
The question was whether Andruna should keep it from a copied disk or
profile, or from other ordinary programs of the same user, beyond the
ACLs of ADR 0036. Three layers were checked on the reference laptop
(Windows 11 Pro, NVMe):

1. **Tighter ACLs.** The data directory has a protected DACL (the user,
   SYSTEM, the package SID). Removing the user was tried with eight DACLs,
   including conditional ACEs on the package and capability SIDs and an
   `ALL APPLICATION PACKAGES` grant: in every case the container was
   denied too, because Windows grants an AppContainer process access only
   when both its user SIDs and its package or capability SIDs are granted
   (`crates/andruna-sysd/tests/appcontainer.rs`,
   `data_at_rest_and_what_the_user_can_still_read`). A normal
   medium-integrity process of the same user can therefore read and write
   every app's data; it could also start a process in a package's
   container or read a container process's memory.
2. **NTFS EFS.** It works from the containers: a package's container
   created files in an encrypted directory, they were encrypted, it read
   them back, and another package's container was still refused. EFS keys
   are the user's (DPAPI), so the same user's programs read the files
   anyway; only a copy without the user's password is kept out. Windows
   Home does not offer it, and if the password is reset rather than
   changed (by an administrator, or a recovery that resets it), Windows
   can no longer decrypt the files: the data is lost unless the user
   backed up the EFS key.
3. **A file layer in andruna-lx** with a key wrapped by the TPM: covers
   every edition, but the key must be in the app process, which the
   user's programs can read; it needs encrypted shared writable `mmap`,
   sparse files, truncation and crash-safe headers in lx, and a lost or
   reset TPM makes the data unreadable.

I/O cost measured with `bench/data-at-rest` (release build, 3 runs each,
median; `xts` models the lx layer: XTS-AES-256 per 4 KiB block through
CNG and a 64-byte header per file):

| Mode | Seq write MiB/s | Seq read cached MiB/s | Seq read disk MiB/s | 4 KiB write + flush per 8, ops/s | 4 KiB read disk, ops/s | 4 KiB files created/s | 4 KiB files read/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| plain | 1088 | 6938 | 2053 | 9445 | 12048 | 2361 | 9605 |
| efs | 873 | 5511 | 1428 | 9049 | 11524 | 542 | 7150 |
| xts | 777 | 2703 | 1280 | 9826 | 11160 | 1423 | 8339 |

EFS costs 20 to 30 % of sequential throughput and makes file creation
about 4 times slower; the lx layer costs about as much, more for cached
reads.

## Decision
- **No directory encryption**, not by default and not as an option.
  Users must never lose their data, and every layer above can make app
  data unreadable after a password reset, a TPM reset or a move to
  another PC, while none of them stops programs of the same user.
- **Nothing ever encrypts existing user data.** Andruna does not mark
  directories or files encrypted; a test checks that app data stays
  unencrypted.
- **ACLs stay as ADR 0036 made them**: the tightest that keeps the
  container working, which the test checks.
- **Secrets are protected through the keystore** (ADR 0091): apps that
  keep keys in the Android Keystore, as Android recommends for sensitive
  data, get keys bound to the TPM, and data they encrypt with them is
  unreadable off the PC.

## Consequences
- App files are readable by programs running as the same Windows user
  and by administrators, and a copy of the disk or profile contains them
  in the clear. Users are told so plainly (security spec, privacy page).
- No data loss from password resets, TPM resets or profile moves for app
  files; only keys in the keystore are bound to the TPM (ADR 0091).
- No I/O cost on app data.
