# 0069 - The manager talks to sysd over the pipe protocol, not Binder

**Status:** proposed, 2026-11-29

## Context
The architecture named Binder for the manager as well as for apps, "so
there is one IPC system" (02-architecture.md, IPC), through a small C#
client. The manager is a Windows process that sysd does not start; it
already speaks the named-pipe protocol of `andruna-ipc` for everything it
does (library, install, uninstall, diagnostics, events). Spike S6 had to
decide how it receives system dialogs from sysd and answers them
([results](../plan/spike-results/S6.md)).

S6 built a C# client of Andruna's Binder transport (ADR 0025: control
pipe, shared-memory lanes, receive buffer; `spikes/s6/cs`) and ran it
against the broker with a guest-like peer, in both directions:

| Path (same laptop, release builds) | p50 | p99 |
| --- | ---: | ---: |
| Binder, C# client prototype, 100 B, spinning | 7.7 to 8.7 us | 54 to 84 us |
| Binder, C# client prototype, 100 B, no spinning | 25 to 27 us | 99 to 137 us |
| Pipe, the manager's `SysdClient` (async), Ping | 33 to 37 us | 119 to 156 us |

Both are three orders of magnitude below the 150 ms dialog budget; a
dialog's time goes to the window (40 to 90 ms warm). Latency does not
decide. What does:

- **Identity.** The broker trusts the pid-to-uid table sysd fills for the
  processes it starts. The manager is not one of them, so sysd would have
  to admit it by checking its process at connection time, which is what the
  pipe server already does (`GetNamedPipeClientProcessId`). Binder adds no
  stronger identity for this caller, and it puts the manager on the bus
  every app process is on: a dialog service there must defend itself
  against app callers. The pipe is user-only and unreachable from
  AppContainer apps (ADR 0036), and sysd refuses dialog requests from app
  host pids, so an app can never answer its own permission request.
- **Bootstrapping.** The broker's pipe name carries sysd's pid; the manager
  would still need the pipe to find and join it.
- **Code in C#.** The prototype is about 400 lines of unsafe C# for the
  transport alone. A usable client also needs the reference protocol
  (`BR_INCREFS`, `BR_ACQUIRE`, death notices), dedicated looper threads
  (lanes are per thread; async code moves between threads), Parcel with
  interface tokens and stability headers, and interface stubs written by
  hand: the AIDL compiler has no C# backend.
- **Lifetime.** A background manager must not keep sysd running (ADR
  0033); the pipe already has passive connections for that.

## Decision
- The manager and other Windows-side clients (andruna-launch) talk to sysd
  over the `andruna-ipc` pipe protocol. Binder remains the IPC system of
  guest processes. 02-architecture.md and 03-components.md say so.
- System dialogs use new pipe messages (range 0x0020..=0x002F, ADR 0070).
  When a framework service in the guest (the permission service) needs a
  dialog, it asks sysd (that path is decided with the framework build) and
  sysd queues it for the manager; the manager never joins the Binder bus.
- The C# Binder client stays a spike (`spikes/s6/cs/S6.Probe/BinderClient.cs`).
  Its agreed shape, if a Windows process ever needs Binder: one
  `BinderClient` per process (control pipe, receive buffer), a lane per
  dedicated thread, a packed write stream built by a `StreamWriter`, and
  hand-written stubs per interface.

## Consequences
- One more hop for guest-originated dialogs (guest, sysd, pipe,
  manager); measured cost of the pipe part is tens of microseconds.
- The manager's protocol grows with each feature in `andruna-ipc`, with its
  golden files and C# codec tests, as before.
- Spec text that said "Manager and sysd: Binder" is changed by this ADR.
