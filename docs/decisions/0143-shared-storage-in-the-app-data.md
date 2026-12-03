# 0143 - Shared storage in each app's own data

**Status:** proposed, 2026-12-03

## Context
On Android, the primary shared storage volume ("Internal shared storage",
`/sdcard`) is always mounted, and it always has the standard directories
(`Download`, `Pictures`, `DCIM`, `Documents` and the others of
`Environment.STANDARD_DIRECTORIES`). File managers, downloaders and
editors list it, write to `Download`, and treat a volume that is not
`mounted` as an error ("storage is no longer available").

Until now Andruna's system server reported the primary volume at
`/sdcard` in state `removed` (D-19, the mapping of shared storage to the
user's Windows folders, is not built). An app process sees `/` in its own
data directory, so `getExternalFilesDir` already worked: the app made
`/sdcard/Android/data/<package>` itself, in its own data. Teyin, a file
manager, found no `/sdcard` and no `Download` folder and showed an empty
storage screen.

Teyin also showed that `appops.checkOperationForDevice`, the call behind
`AppOpsManager.checkOpNoThrow`, took the unsupported path. Its empty reply
reads as 0, `MODE_ALLOWED`: every app was told it held every operation,
all files access (`MANAGE_EXTERNAL_STORAGE`) included.

## Decision
- **The primary volume is `mounted`**, described as Android describes it
  ("Internal shared storage"), at `/sdcard`. Each app's `/sdcard` is a
  directory of its own data: andruna-app makes it with the standard
  directories when the app's process starts (`framework::prepare`).
  Files the app writes there are real and persist with the app's data.
- **The app ops checks are served** (`checkOperationForDevice`,
  `checkOperationRaw`, `checkOperationRawForDevice`, `checkAudioOperation`,
  `noteOperationForDevice`) with the operation's default mode, as
  `checkOperation` already was.
- **All files access follows its permission** (`MODE_DEFAULT` instead of
  Android's default `MODE_ERRORED`). `MANAGE_EXTERNAL_STORAGE` is granted
  at install to an app that requests it, as every permission outside the
  runtime ones is (ADR 0134); an app that does not request it has no all
  files access. Android asks the user on a settings page that Andruna does
  not have. Since an app's shared storage holds only its own files, the
  access gives the app nothing it could not already read and write.

## Consequences
- Apps see shared storage as on a device: file managers list `Download`
  and the other folders; apps that save to `Download` or `Pictures`
  succeed.
- What an app saves there is visible only to that app: not to other apps,
  not to Windows, and not to the media store (ADR 0128). It is removed
  with the app's data at uninstall, unlike on Android. D-19 (the user's
  folders) remains the proper fix; until then the user cannot open a
  download an app saved. Recorded in docs/plan/quality-debt.md.
- All files access granted without the user's answer is recorded as
  quality debt: the proper fix is the special app access page (sysd's
  dialog), with Android's `MODE_ERRORED` until the user allows it. It
  must come with D-19, when the access would reach the user's files.
- Tests: `crates/andruna-sysd/tests/system_services.rs` (the volume is
  mounted, `Download` exists and takes a file, an app without
  `MANAGE_EXTERNAL_STORAGE` is not a storage manager); andruna-app's
  `framework` unit test (the standard directories); the sweep's use stage
  for Teyin (open `Download`).
