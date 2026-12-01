# 0074 - File pickers: sysd grants documents and passes open handles

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-29)

## Context
Apps reach the user's files through the Storage Access Framework
(`ACTION_OPEN_DOCUMENT`, `ACTION_CREATE_DOCUMENT`,
`ACTION_OPEN_DOCUMENT_TREE`): a system picker, then a `content://` URI
the app opens with `ContentResolver`. In Andruna an app runs in an
AppContainer that reaches only its own directories (ADR 0036); the
picker must run outside it, and the app must then reach exactly what the
user chose (04-security.md: storage brokered by sysd). Two ways to give
the access:

- **ACL grant:** add an ACE for the package SID to each chosen file or
  folder. It changes the security descriptors of the user's files, needs
  `WRITE_DAC` on them, persists after the app no longer needs it (and
  after uninstall, unless every ACE is found and removed), does nothing
  on file systems without ACLs (FAT, exFAT drives, some network shares),
  and for a tree grants the whole subtree through inheritance, including
  what a junction inside it points to.
- **Handle brokering:** sysd keeps a grant record and opens the file
  itself when the app opens the URI, then passes the open handle. This
  is Android's own model: a provider returns a `ParcelFileDescriptor`
  that Binder carries to the app.

## Decision
- **Picker.** The system server asks sysd (broker channel, `DocPick`);
  sysd queues a file picker dialog (type 3, ADR 0070) with the MIME
  types, the Windows patterns derived from them, multiple selection, the
  suggested name and a start folder (the folder of `EXTRA_INITIAL_URI`
  when the caller holds it, else Pictures, Videos, Music, Documents or
  Downloads by type). The manager shows the Windows file dialog (the
  Common Item Dialog) on a thread of its own, titled with the app's name
  in Andruna's language, and returns the paths (`FinishPicker`, 0x0024).
  An app cannot answer its own picker (ADR 0070).
- **Grants, not ACLs.** sysd records a grant per chosen path: package,
  path, file or tree, read and write (Android's picker grants both), a
  random 128-bit token. The app's URI names the token, never the path:
  `content://org.andruna.documents/document/<token>`,
  `.../tree/<token>`, and documents in a tree as
  `DocumentsContract.buildDocumentUriUsingTree` builds them (document id
  `<token>/<relative path>`).
- **Opening.** `DocOpen` checks the grant for the calling package and the
  mode, opens the file in sysd (sharing read, write and delete, as
  Android does), and duplicates the handle into the system server, which
  returns it to the app as the call's `ParcelFileDescriptor`. Paths in a
  tree are checked by name (no `..`, streams, device names) and, after
  opening, by the path Windows resolved, which must be inside the tree:
  a junction or link inside the folder cannot reach outside it.
- **Lifetime.** Grants last while sysd runs (Android: until restart);
  `takePersistableUriPermission` keeps them in `documents\grants.tsv`
  under sysd's data directory, at most 512 per package (the oldest is
  released). Uninstalling a package removes its grants.
- **Created documents.** The save dialog asks before replacing; sysd
  creates the file and grants it. `createDocument` in a tree adds
  ` (1)`, ` (2)` to a name that exists, as Android's providers do.

## Consequences
- No user file's security changes; access ends with the grant; works on
  every file system Windows can open.
- Every open goes through sysd (one broker round trip), which is also
  where access can be audited and refused.
- The app holds a handle sysd opened as the user: it can read and write
  that one file, nothing else. A tree grant reaches files below the
  chosen folder only through sysd.
- The handle reaches the app through the system server's descriptor
  table and Binder; adopting a Windows handle as a descriptor in the
  system server is part of the framework work.
- Not done: the Java documents provider and picker activity
  (framework build; documented in docs/plan/phase4/clipboard-and-files.md),
  MediaStore, `ACTION_GET_CONTENT` with read-only grants, renaming and
  moving documents, Windows privacy settings for file access.
