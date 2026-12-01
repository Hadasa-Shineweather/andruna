# 0090 - The system server's brokered services and the picker without an activity

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-29)

## Context
ADR 0073 and ADR 0074 put the clipboard and the user's files in sysd and
named the system server's part: a `clipboard` service, a documents
provider and a picker. On Android the picker is DocumentsUI, an app with
its own activity, started by the activity manager for
`ACTION_OPEN_DOCUMENT` and friends, and the providers are
`ContentProvider` subclasses whose permission checks need a `Context`
(the system server has none: no `ActivityThread` of its own). Andruna's
picker is the Windows file dialog the manager shows (ADR 0070), and
sysd's grants are the access check. The cursor natives (`CursorWindow`)
that carry a provider's query results across Binder are not built.

## Decision
- **`clipboard`** (`ClipboardService`, `IClipboard`) forwards each call to
  sysd with the Binder caller's uid and the package it claims, checked
  against the packages sysd announced for that uid (a mismatch is a
  `SecurityException`, as on Android). A clip sysd will not give (no
  focus, locked session, no broker) is an empty clipboard. Change
  listeners are kept per package; sysd's `ClipChanged` names the packages
  to call.
- **Providers as `IContentProvider`** (`BrokerProvider`, a
  `ContentProviderNative`) for `org.andruna.documents` and
  `org.andruna.clipboard`, returned by the activity manager's
  `getContentProvider`. `openFile`, `openAssetFile` and
  `openTypedAssetFile` ask sysd (`DocOpen`, `ClipOpen`) and return the
  adopted handle (ADR 0089); `getType` uses `DocQuery`;
  DocumentsContract's `createDocument` and `deleteDocument` (`call`) use
  `DocCreate` and `DocDelete`. `query` and the other methods throw
  `UnsupportedOperationException` and are counted, until the cursor
  natives exist.
- **No picker activity:** `IActivityTaskManager.startActivity` with
  `ACTION_OPEN_DOCUMENT`, `ACTION_GET_CONTENT`, `ACTION_CREATE_DOCUMENT`
  or `ACTION_OPEN_DOCUMENT_TREE` returns `START_SUCCESS`, asks sysd for a
  picker (`DocPick`) on a thread of its own and sends the calling
  activity an `ActivityResultItem`: `RESULT_OK` with the URI (several in
  `ClipData`) and the read, write and persistable grant flags, or
  `RESULT_CANCELED`. The app sees what it sees on Android when a picker
  activity finishes: onPause, onActivityResult, onResume. Other intents
  of `startActivity` answer `START_INTENT_NOT_RESOLVED` and are counted.
- **The broker codec in Java** (`BrokerCodec`) is plain Java, tested on
  the host JDK against the Rust golden parts
  (`crates/andruna-ipc/tests/golden/v1-broker.txt`).

## Consequences
- An app's copy, paste, open and save reach the Windows clipboard and the
  user's files through the framework's own client classes, unchanged.
- No DocumentsUI process and no window of Andruna's in the app's task:
  the Windows dialog is the picker, owned by the manager.
- `DocumentFile` and `DocumentsContract.queryDocument`-style metadata
  reads fail with `UnsupportedOperationException` until `CursorWindow`
  is built; reading and writing the document itself works.
- Images an app copies are sent as their URI, not read as the app (the
  system server has no `ContentResolver` of the caller yet).
