# 0104 - Broadcasts and pending intents that can be sent

**Status:** proposed, 2026-12-01

## Context
The activity manager kept pending intents (ADR 0097) but sending one did
nothing, and there were no broadcasts at all: registerReceiver and
sendBroadcast took Android's unsupported path. Alarms (ADR 0105), many
libraries (WorkManager, androidx lifecycle helpers) and apps of the app
sweep (FOSDEM) rely on both.

## Decision
- **Runtime receivers.** `registerReceiver(WithFeature)` records the
  receiver's filters for its attached process; `unregisterReceiver` and the
  process's death remove them. No sticky intent is returned.
- **Sending.** `broadcastIntent(WithFeature)` delivers, on one broadcast
  thread in the order sent, to runtime receivers whose filter matches
  (`IntentFilter.match`), honoring the intent's package, the receiver's
  required permission, the sender's required permissions and
  RECEIVER_NOT_EXPORTED (same uid or the system only), through
  `IApplicationThread.scheduleRegisteredReceiver`.
- **Manifest receivers** of a running process get a broadcast that names
  their package or component (`scheduleReceiver`), with their `exported`
  and `permission` attributes. A broadcast does not start a process.
- **Ordered broadcasts** go to one receiver at a time; each finishes with
  `finishReceiver` (result code, data, extras, abort) before the next, at
  most 10 s (Android's foreground timeout, without the ANR); the sender's
  result receiver gets the final result.
- **Pending intents** (`sendIntentSender`, `IIntentSender.send`, the alarm
  service) fill the sent intent into the stored one (not for
  FLAG_IMMUTABLE), cancel a FLAG_ONE_SHOT one and are sent as their
  creator: a broadcast through the above; an activity is launched in its
  package's running process with that intent (`getIntent()`), or, when the
  process is not running, sysd is asked to start it on its usual start
  path (`@andruna start <package> <activity>`) and the activity gets the
  intent when the process attaches. Service pending intents are counted
  as missing.

## Consequences
- Apps get Android's broadcast semantics for the common cases; what is
  left out (processes started by broadcasts, sticky and protected
  broadcasts, broadcast queues and options, services) is listed in
  docs/plan/quality-debt.md.
- Tests: `crates/andruna-sysd/tests/alarm.rs` (an ordered broadcast with a
  result, a manifest receiver, a PendingIntent broadcast from an alarm, in
  the real guest), `framework::tests::start_replies`.
