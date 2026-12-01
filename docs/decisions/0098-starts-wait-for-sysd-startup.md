# 0098 - App starts wait for sysd's startup

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-12-01)

## Context
sysd binds its pipe and answers requests before it starts the Binder
broker, servicemanager, the input services and enables the framework
(`serve` in crates/andruna-sysd/src/lib.rs): the launcher waits for the
ready event, but any client that finds the pipe already there (a second
launcher, the manager, the app sweep, a script) can send `StartPackage` in
that window. The supervisor then saw no framework and started the app with
the plain host entry; a framework app aborted on a missing `/dev/binder`.
The app sweep hit this on its first run and worked around it by waiting
for the ready event itself.

## Decision
- sysd marks its startup as in progress before the pipe server starts and
  as done after the framework step (enabled or unavailable), right before
  the ready event.
- `StartPackage` and `StartActivity` wait for the startup, at most 60 s
  from the request (`STARTUP_WAIT`, above servicemanager's own 30 s
  limit). Other requests (status, install, dialogs) are answered at once.
- A start whose wait runs out is refused with `Busy` and a message saying
  that sysd is still starting; if the startup fails (sysd is going down) a
  waiting start is refused with `Internal`. A start is never run without
  the framework because the framework was not ready yet.
- No new protocol code: the launcher already maps `Busy` to its "busy"
  message, and clients without a request timeout simply get the answer
  later.

## Consequences
- The first start after sysd launched takes as long as Binder and
  servicemanager take to come up (typically well under a second); sysd
  logs `start_waited_for_startup` with the time.
- Tests: `tests/server.rs` (waiting, timeout, failed startup through the
  real pipe server) and `tests/process.rs`
  (`start_right_after_launch_waits_for_the_framework`: the executable, a
  `StartPackage` as soon as the pipe answers, the framework path taken
  when servicemanager and the framework are staged).
