# 0053 - InputChannel on message-mode pipes

**Status:** proposed, 2026-11-28 (phase 3, input into the framework; the
maintainer delegated the decision and reviews it)

## Context
On a device, each window's `InputChannel` is an `AF_UNIX`,
`SOCK_SEQPACKET` socket pair: the input dispatcher writes `InputMessage`s
on one end, the app's `InputConsumer` (libinput, under the framework's
`InputEventReceiver` and `ViewRootImpl`) reads them on the other, polls
the descriptor in its `Looper` and answers with `FINISHED` and `TIMELINE`
messages. The end travels to the app as a file descriptor in a Binder
reply (`InputChannelCore`, a `ParcelFileDescriptor`). andruna-lx has
socket pairs inside one process only. The compositor (in sysd) is the
dispatcher and does not run lx. ADR 0032 gave each window a shared-memory
channel with Andruna's own message format until this was settled; the
framework needs Android's format and a descriptor it can poll.

Options for the cross-process transport: (a) a message-mode named pipe,
one handle per end; (b) the shared-memory rings of ADR 0032 behind an lx
descriptor (a section and two events per end); (c) a new lx socket type
across processes through a broker.

## Decision
- **Transport: one duplex, message-mode named pipe per channel**
  (`andruna-seqpacket`). Windows keeps message boundaries, reports a
  closed peer (`DEAD_OBJECT`), bounds each direction with a 32 KiB quota
  (`InputChannel`'s socket buffer) and gives one handle per end, which can
  be inherited, duplicated into an AppContainer process, or passed through
  Binder like a regular file. Both ends are overlapped, so one thread
  waits for messages while another sends. Unnamed in practice: a random
  name, one instance, created and connected at once, remote clients
  refused.
- **In guest processes the end is an lx socket.** `andruna_lx::hostsock`
  installs a `SOCK_SEQPACKET` socket for the guest and bridges its peer
  to the pipe with two host threads, so `send`, `recv`, `poll`, `epoll`
  and `fcntl` behave as for a socket pair and libinput's `InputChannel`
  is used unmodified. A full guest receive queue stops the bridge, the
  pipe fills and the dispatcher's non-blocking send reports
  `WOULD_BLOCK`. Binder passes such a descriptor as its pipe and the
  receiver gets such a socket again (andruna-binder-device).
- **Messages are Android's `InputMessage`** (frameworks/native
  `InputTransport.h`), written by the compositor in Rust with compile-time
  layout assertions matching Android's `StructLayout_test`. Motion events
  with historical samples are published one message per sample with one
  event id, so the consumer batches and resamples them as on a device.
- **Delivery to the app.** Now: the compositor creates the pair, keeps
  its end on the window, and sends the app's end as `InputChannel
  {handle}` on the window channel (ADR 0047), or a host passes it as an
  inherited handle (`andruna-elf --host-fd`). With the window manager,
  the same end is the `InputChannel` of `IWindowSession.addToDisplay`'s
  reply, through Binder.
- **The window channel keeps the surface handshake**; key, motion and
  focus events move to the `InputChannel` once a window has one. IME
  events do not go on either: they belong to the input method service.

## Consequences
- The framework's input path runs unchanged: `InputEventReceiver`,
  batching, resampling at the Choreographer's frame time, finished
  signals, timelines.
- Each received message costs two thread handoffs in the app (pipe to
  bridge to guest); measured in the phase notes. Option (b) would avoid
  them but needs three handles per end and its own Binder passing.
- An app can only stall its own pipe; the dispatcher keeps at most one
  write in flight per channel and drops events while the pipe is full.
- Descriptors cannot be sent over these sockets (`SCM_RIGHTS`);
  `InputChannel` sends none.
