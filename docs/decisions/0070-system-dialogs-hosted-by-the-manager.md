# 0070 - System dialogs: a queue in sysd, shown by the manager

**Status:** proposed, 2026-11-29

## Context
Android shows some dialogs from the system, not from the app: the runtime
permission request (P-22), the crash dialog (P-23), later the account
chooser and install confirmation. In Andruna they must look like Windows
dialogs and appear within 150 ms (spike S6). sysd is headless; the
manager has the UI stack and runs in the background while apps run (ADR
0033). The crash dialog came from the event stream, which is a broadcast
ring: a manager that starts after the crash never shows it, and two
managers would both show it. A permission request also needs exactly one
answer, from a trusted process, back to the requester.

## Decision
- **Queue in sysd** (`andruna-sysd::dialogs`). sysd's services queue a
  dialog and wait for the choice (`Dialogs::request`, the permission
  service) or not (`Dialogs::post`, the crash dialog, dropped after 60 s
  when no manager takes it).
- **Claiming.** The manager long-polls `WaitDialog` (0x0020, with its UI
  locale) on a passive connection; the answer hands it the oldest dialog,
  with the app's label in that locale and its icon. From then on only that
  process may report it shown (`DialogShown`, 0x0021) or answer it
  (`FinishDialog`, 0x0022). App host processes may do neither. When the
  holder's process ends, the dialog returns to the queue.
- **Cancellation.** When the requester gives up (timeout, later: the
  activity finished), the holder learns it in its next `WaitDialog` answer
  and closes the window without a choice.
- **Starting the manager.** When a dialog is queued and no live manager
  polls, sysd starts `Andruna.Manager.exe --background` (the product
  instance; at most once per 10 s unless the last one polled and ended).
  sysd lets the claiming manager take the foreground
  (`AllowSetForegroundWindow`), since the app's window is sysd's.
- **Permission dialog.** One permission group per dialog, as Android asks.
  Answers: "While using the app", "Only this time", "Don't allow" for the
  groups with one-time grants (camera, microphone, location), else
  "Allow", "Don't allow"; closing the window is "dismissed" (Android's
  back key). No answer is the default button. The question is worded per
  group in Hebrew and English with the app's label isolated
  bidirectionally. Recording the grant (and "don't ask again" after
  repeated denials) is the permission service's job, not the dialog's.
- **Crash dialog** uses the same queue. The AppCrashed event stays for
  diagnostics; the manager shows a crash from the event only when sysd
  does not know `WaitDialog`.
- **Test trigger.** `RequestDialog` (0x0023) queues a dialog from a pipe
  client and waits for the choice, only when sysd runs with
  `--test-dialogs`; the product refuses it (NotPermitted).
- **Warm-up.** A background manager builds one permission window without
  showing it, so the first dialog does not pay for loading the window code.

## Consequences
- Measured (S6, Release manager, x64 laptop): request to first frame 38 to
  58 ms warm (p50 46 ms), 86 to 94 ms for the first dialog of a background
  manager, 450 to 550 ms when sysd has to start the manager.
- A permission request needs a running or startable manager; without one
  it fails with `NoDialogHost` after 15 s.
- Not done: the guest-side permission service that calls
  `Dialogs::request` (framework build), Windows privacy settings (the other
  half of P-22), location's precise/approximate choice, the account chooser.
