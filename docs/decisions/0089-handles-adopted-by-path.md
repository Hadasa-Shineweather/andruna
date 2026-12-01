# 0089 - Handles passed to the system server open as /dev/andruna-handle

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-29)

## Context
sysd gives the system server Windows handles it made for it: the broker
channel (a sequenced-packet pipe, ADR 0073), the files a document grant
opens (`DocOpen`, ADR 0074), clipboard images (`ClipOpen`) and, with the
window manager, each window's `InputChannel` pipe (ADR 0053). The Binder
device already turns handles that arrive in a transaction into
descriptors, but these arrive outside Binder: as a value on the control
channel or in a broker reply. The system server is Java: it can open a
path, read and write a descriptor (`android.system.Os`), and wrap one in a
`ParcelFileDescriptor`, but it has no way to name a Windows handle, and a
JNI library of Andruna's own would be one more native build for one call.

Options: (a) a JNI library in the system server; (b) an lx `ioctl` on a
device (libcore's `Os.ioctlInt` cannot pass the value in); (c) an lx path
that adopts the handle its name gives; (d) inherited handles installed as
fixed descriptors at start (does not cover handles that arrive later).

## Decision
- **lx serves `/dev/andruna-handle/<value>`** (`andruna_lx::handles`):
  `open` of the path takes ownership of that handle in the calling
  process and returns a descriptor for it, chosen by the object: a
  sequenced-packet pipe end becomes an `AF_UNIX`, `SOCK_SEQPACKET` socket
  (`hostsock`, as for `--host-fd`), a disk file a regular file with the
  access mode of the `open` flags, a section a shared memory object.
  Anything else fails with `ENXIO` and is left as it was; a malformed
  name is `ENOENT`.
- **Only where the host enables it:** the system server (`Entry::System`,
  andruna-app's host mode) and `andruna-app --adopt-handles` (tests).
  Elsewhere the path does not exist. Adoption gives no access the process
  does not hold: the handle is already in its own table.
- **The broker channel at start:** after the system server's process is
  created, sysd makes a pipe pair, serves one end (`Broker::serve`, with
  the process as the peer handles are duplicated into), duplicates the
  other into the process and sends `broker <value>` on the control
  channel (ADR 0051). The system server opens it on its control thread
  and keeps it for the clipboard service and the providers.
- **Reply handles:** `Reply::Handle` values are opened the same way, with
  the access the caller's mode asks for, and returned as the call's
  `ParcelFileDescriptor`; Binder then passes the file to the app as it
  passes any regular file.

## Consequences
- No native code in the system server beyond the framework's own; the
  handles are ordinary descriptors from the moment they are opened.
- A handle value is adopted once: the descriptor owns and closes it. A
  second `open` of the same value names whatever the value names then,
  as with a stale descriptor number.
- If the broker channel cannot be made, the system server runs without
  it: the clipboard reads as empty and pickers are cancelled, with a
  warning in sysd's log.
- Not done: the window manager's `InputChannel` handles through the same
  path (the window session's work, `java/services` `InputChannels`
  is ready for it).
