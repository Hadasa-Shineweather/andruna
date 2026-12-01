# 0073 - The clipboard is Windows', brokered by sysd

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-29)

## Context
D-18 asks for text, rich text, images and URIs on the clipboard between
Android apps and Windows programs. Android's `ClipboardManager` talks to
the system server's `clipboard` service (`IClipboard`). App processes and
the system server run in AppContainers; a container can be kept off the
clipboard by job UI limits and should not read it at will. Android 10
and later let only the focused app (or the default IME) read the
clipboard; Android 12 adds a "pasted from" notice. The system server's
Java services are not on main yet (the framework build, ADR 0051).

## Decision
- **One clipboard.** There is no Android clipboard beside Windows': an
  app's `setPrimaryClip` writes the Windows clipboard, `getPrimaryClip`
  reads it. sysd does it (`andruna-sysd::clipboard`), on a message-only
  window that owns what sysd writes and listens with
  `AddClipboardFormatListener`.
- **Formats.** Text of all items (one per line; a URI item without text
  as its URI) to `CF_UNICODETEXT`; the first item's HTML to
  `HTML Format` (CF_HTML, UTF-8); an image to `PNG` and `CF_DIB`
  (decoded and encoded with WIC). From Windows: text and HTML become one
  item, an image (`PNG`, else `CF_DIB`) an item with the URI
  `content://org.andruna.clipboard/image/<sequence>` that sysd serves as
  a PNG file handle. Explorer file lists are not offered (D-16 covers
  files). While the Windows clipboard still holds an app's clip (same
  sequence number), readers get that `ClipData` as set (label, MIME
  types).
- **History.** Writes are ordinary copies, so Windows clipboard history
  and cloud clipboard work as for any program; reading never writes. A
  clip with `ClipDescription.EXTRA_IS_SENSITIVE` gets
  `CanIncludeInClipboardHistory` and `CanUploadToCloudClipboard` set to 0,
  and such marks on Windows content set `sensitive` for apps.
- **Privacy.** A read succeeds only when the caller's package owns the
  foreground window (a task window of sysd, or a window of its process);
  otherwise the app sees an empty clipboard, as on Android. Writing and
  clearing are allowed in the background. Change listeners are told only
  while their app has the focus. The "pasted from" notice is a later
  item.
- **Interface to the framework.** The system server's `clipboard`
  service forwards each `IClipboard` call with the caller's uid and
  package over the broker channel (`andruna_ipc::broker`, a
  sequenced-packet pipe sysd gives the system server, as andruna_inputd's
  IME channel). Large clips go in parts. Images an app sets are read by
  the system server as the app (its `ContentResolver`) and sent as
  bytes.

## Consequences
- Copy and paste work both ways with any Windows program, Hebrew and
  right-to-left text included; tested on the real clipboard
  (`crates/andruna-sysd/tests/clipboard.rs`, from a separate Windows
  process).
- An app in the background cannot read what the user copied; an app
  that relies on reading at start-up sees nothing until it has the
  focus, as on Android 10 and later.
- Windows refuses the clipboard while the session is locked; calls fail
  then (the system server reports an empty clipboard).
- Not done: the Java `clipboard` service (framework build), the IME
  exception (Andruna has no Android IME), "pasted from" notices, rich
  content beyond HTML (RTF), Explorer file lists.
