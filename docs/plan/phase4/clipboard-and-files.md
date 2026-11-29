# Phase 4: clipboard and file pickers

Phase 4 asks for the clipboard (D-18) and file pickers (Storage Access
Framework, brokered by sysd, 04-security.md). This track implements
sysd's side, the manager's side and the protocol the system server
will use; the Java services wait for the framework build (ADR 0051).
Decisions: [ADR 0073](../../decisions/0073-clipboard-brokered-by-sysd.md)
(clipboard), [ADR 0074](../../decisions/0074-document-grants-by-handle.md)
(document grants).

## What runs where

```
app (AppContainer)            system server (Java)           sysd                       manager
ClipboardManager --Binder-->  clipboard service  --broker-->  clipboard: Windows clipboard
ContentResolver  --Binder-->  documents provider --broker-->  documents: grants, open
startActivity(OPEN_DOCUMENT)  picker activity    --broker-->  dialog queue  --pipe-->   Windows file dialog
```

- **sysd** (`crates/andruna-sysd`): `clipboard` (the Windows clipboard,
  formats, focus rule, change notices), `documents` (pickers through the
  dialog queue, grants, URIs, opening files, trees, persisted grants),
  `broker` (the system server's channel), `dialogs` (file pickers carry
  paths in their answer).
- **Protocol** (`crates/andruna-ipc`): dialog type 3 (file picker),
  `FinishPicker` (0x0024) and `PickResult` (0x8024) on the pipe; the
  broker channel (`broker.rs`) with its calls and notices.
- **Manager** (`ui/`): `FilePickerPrompt` (title, button, filter in
  Hebrew or English), `WindowsFileDialog` (the Common Item Dialog on an
  STA thread of its own), the dialog pump's picker path and
  `FinishPicker`.

## The interface the Java services call

The system server receives one end of a sequenced-packet pipe from sysd
(as andruna_inputd receives its IME channel, ADR 0054) and speaks
`andruna_ipc::broker` on it: one writer per direction, a call per Binder
call with the caller's uid and package (`Binder.getCallingUid()` and the
package manager's name for it), replies matched by `seq`, notices with
`seq` 0. `crates/andruna-ipc/README.md` lists the messages.

`clipboard` service (`IClipboard`), what each method sends:

| `IClipboard` | Call | Result |
| --- | --- | --- |
| `setPrimaryClip(clip, pkg, ...)` | ClipSet: label, MIME types, `EXTRA_IS_SENSITIVE`, items (text, HTML, URI; an image URI is read as the app with `ContentResolver.openInputStream` and sent as bytes with its type) | Done |
| `getPrimaryClip` | ClipGet | Clip or none (returns null) |
| `getPrimaryClipDescription` | ClipDescription | Clip without items |
| `hasPrimaryClip`, `hasClipboardText` | ClipHas | two booleans |
| `clearPrimaryClip` | ClipClear | Done |
| `addPrimaryClipChangedListener` / remove | ClipWatch on / off | Done; ClipChanged names the packages to call `dispatchPrimaryClipChanged` on |

An item URI under `content://org.andruna.clipboard/` is served by the
system server's provider for that authority with ClipOpen (a read-only
PNG handle). sysd decides the focus rule; the service does not repeat it.

Documents provider (authority `org.andruna.documents`, a
`DocumentsProvider` in the system server) and the picker activity
(replacing DocumentsUI for `ACTION_OPEN_DOCUMENT`,
`ACTION_CREATE_DOCUMENT`, `ACTION_OPEN_DOCUMENT_TREE`,
`ACTION_GET_CONTENT`):

| Framework | Call | Result |
| --- | --- | --- |
| picker activity, `onCreate` | DocPick: action, MIME types (`getType()` and `EXTRA_MIME_TYPES`), `EXTRA_ALLOW_MULTIPLE`, `EXTRA_TITLE`, `EXTRA_INITIAL_URI` | Docs: `setResult(RESULT_OK)` with the URI (or `ClipData` of URIs) and `FLAG_GRANT_READ_URI_PERMISSION | FLAG_GRANT_WRITE_URI_PERMISSION | FLAG_GRANT_PERSISTABLE_URI_PERMISSION`; empty: `RESULT_CANCELED`; NoDialogHost: `RESULT_CANCELED` and a log line |
| `openDocument(id, mode, signal)` | DocOpen: the document URI, the mode | Handle: adopt as a descriptor, return `ParcelFileDescriptor.adoptFd` |
| `queryDocument`, `queryRoots` (one root per tree grant is not needed: trees are opened by URI) | DocQuery | Docs: the `Document` columns |
| `queryChildDocuments` | DocChildren | Docs |
| `createDocument` | DocCreate | Docs (the new document id) |
| `deleteDocument` | DocDelete | Done |
| `takePersistableUriPermission`, `releasePersistableUriPermission` (activity manager's URI grants) | DocPersist | Done |
| `getPersistedUriPermissions` | DocPersisted | Grants |

Errors map to exceptions: Denied to `SecurityException`, NotFound to
`FileNotFoundException`, Invalid to `IllegalArgumentException`, Io to
`IOException`, Unsupported to `UnsupportedOperationException`.

## Verification

| What | How | Result |
| --- | --- | --- |
| Clipboard formats with the real Windows clipboard | `cargo test -p andruna-sysd --test clipboard`: an app's Hebrew text and HTML read by PowerShell and Windows Forms in another process; Windows text, HTML (as browsers write it) and a bitmap read by the focused app; an app's image pasted by Windows Forms with its pixels; sensitive clips marked out of history; change notices from Windows copies; clearing | passes (needs an unlocked session; skipped while Windows shows the lock screen, failed with `ANDRUNA_REQUIRE_CLIPBOARD=1`) |
| Focus rule, listeners, fidelity of an app's clip | unit tests in `clipboard/mod.rs` (an in-memory clipboard in tests only) | passes |
| CF_HTML | unit tests in `clipboard/html.rs` | passes |
| Grants | `cargo test -p andruna-sysd --test documents`: open, write, truncate, append, other packages refused, persistence across sysd instances, uninstall, trees (children, create with ` (1)`, delete), a junction inside a tree and `..` refused, create mode, MIME filters, initial folder | passes |
| Broker channel | `cargo test -p andruna-sysd --test broker`: a real seqpacket pipe, a picker answered through the dialog queue, handles duplicated into the test process and read and written, a 300 KiB Hebrew clip in parts, notices | passes |
| Pipe | `tests/server.rs`: FinishPicker over the pipe, refused answers, PickResult | passes |
| Manager codec | `ui/tests`: golden payloads (`v1-dialogs.txt`) both ways, the pump's picker path with FakeSysd | passes |
| Windows file dialog | `ui/tests` `WindowsFileDialogTests`: open in Hebrew (title and button checked), a file typed and chosen; save with the default extension; cancellation | passes (needs an unlocked desktop) |
| Whole path | `ui/tests` `RealSysdPickerTests`: the real `andruna-sysd.exe --test-dialogs`, a picker requested on the pipe, shown by the pump as the Windows file dialog, chosen, granted, content URI returned | passes |
| Screenshots | `ANDRUNA_SCREENSHOTS=<dir> dotnet test --filter WindowsFileDialogTests.Screenshots`: open, save and folder pickers in Hebrew and English | taken (`scratch/p4-clipboard-files/screenshots`, not committed) |

The dialog's own controls follow the Windows display language; the
title, the button, the file name label and the filter name follow
Andruna's language. On a Hebrew Windows the dialog is mirrored by
Windows itself.

## Not done

- The Java services: `clipboard`, the documents provider, the picker
  activity, and adopting a Windows handle as a descriptor in the system
  server (framework build, after ADR 0051 lands).
- Starting the broker channel with the system server (`Supervisor::broker`
  and `Broker::serve` are ready; the system server's start-up is on the
  framework branch).
- "Pasted from" notice (Android 12), the IME exception to the focus
  rule, RTF, Explorer file lists on the clipboard.
- MediaStore, `ACTION_GET_CONTENT` with read-only grants, rename and
  move of documents, Windows privacy settings for files.
