# 0094 - What the app sweep counts as onCreate and onResume

**Status:** proposed, 2026-12-01

## Context
The app sweep (ADR 0077) reports for each app whether Application.onCreate
and the launcher activity's onResume ran. Until now it read both from the
system server: `activity_resumed` comes from `activityResumed`, which
ResumeActivityItem sends only after `handleResumeActivity` has added the
activity's window. A real app has a window, and adding it needs the
window, display event and input natives (phase 3, window surfaces), so
every app ends after onResume without the system server ever hearing
about it. "onResume not reached" would then be false, and the sweep could
not tell an app that fails in onCreate from one that fails at its window.
Application.onCreate was only implied by onResume.

## Decision
- **Application.onCreate:** ActivityThread calls
  `IActivityManager.finishAttachApplication` after
  `Application.onCreate` returned. The system server replies
  `@andruna created <package> <pid> <seq>` on its control channel; sysd
  logs it as `application_created`.
- **Activity onCreate and onResume:** Android's Activity writes the event
  log records `wm_on_create_called` (30057) and `wm_on_resume_called`
  (30022) right after the callback returned (Activity.performCreate,
  performResume). andruna-linker's stand-in for logd writes event log
  records as `I/event(<tid>): <tag> [<values>]` lines on the guest's
  standard error when `ANDRUNA_LOG_EVENTS=1` (other binary buffers stay
  dropped). sysd gives apps of a development or test root (`--root`) the
  `NAME=value` entries of `ANDRUNA_APP_ENV`; the sweep's sysd sets
  `ANDRUNA_APP_ENV=ANDRUNA_LOG_EVENTS=1`. The product's apps never get
  sysd's environment.
- The sweep counts onResume when either the system server reported
  `activity_resumed` or the app's event log has `wm_on_resume_called`, and
  says which in the step's detail.
- **The first failure** of an app that ends with an uncaught Java
  exception is read from its own `AndroidRuntime` report: the exception,
  its causes and their top frames, and a cause key that is the same for
  every app it stops (`native <method>`, `not built: <method>`,
  `class <name>`, `service <name>`, else `<exception> at <frame>`). The
  report groups the apps by that key.

## Consequences
- The sweep separates apps that fail before onResume from apps that fail
  at their window, so blockers can be fixed in order of how many apps they
  stop.
- Nothing changes for apps by default: without `ANDRUNA_LOG_EVENTS` the
  event log is dropped as before; `ANDRUNA_APP_ENV` is read only with
  `--root`.
- The event log is Android's own record, written by the app's own code;
  the sweep does not instrument apps or the framework.
