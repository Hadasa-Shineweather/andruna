# 0093 - SQLite and the database natives in libandroid_runtime

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-12-01)

## Context
`android.database.sqlite` (SQLiteDatabase, SQLiteOpenHelper, Room and
every ContentProvider built on them) and `CursorWindow` call natives that
AOSP builds into libandroid_runtime on top of libsqlite. The startup audit
(docs/plan/phase2/startup-blockers.md) lists them on the path of apps that
open a database or read a cursor from a provider; without them each call
throws UnsatisfiedLinkError. SQLite is not one of the fetched AOSP
projects yet.

## Decision
- `platform/external/sqlite` is fetched at the pinned tag (aosp.lock) for
  the framework stage. Its dist/ amalgamation is public domain with an
  explicit dedication; android/ is Apache-2.0 (THIRD_PARTY_NOTICES).
- libsqlite is built as Android builds it (aosp/modules/sqlite.cmake): the
  amalgamation the release's `sqlite-default` link names, Android's
  defines, ICU enabled, and libsqlite3_android (LOCALIZED and UNICODE
  collations, phone number functions). It is linked into
  libandroid_runtime.so with the ART root's libicuuc.so and libicui18n.so,
  instead of being a separate libsqlite.so, so the framework stage ships
  no new file.
- The AOSP JNI sources for CursorWindow, SQLiteConnection, SQLiteGlobal,
  SQLiteDebug and SQLiteRawStatement, and androidfw's CursorWindow.cpp, are
  compiled into libandroid_runtime unchanged.

## Consequences
- Apps get Android's own SQLite behavior and file format, so databases
  are compatible with ones made on a device.
- An app that loads its own copy of libsqlite.so (NDK) still works; the
  platform's is not exported under that name.
- A later libsqlite.so for apps that link the platform library by name
  (not part of the NDK) would move it out of libandroid_runtime.
