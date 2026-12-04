# 0137 - A trust service without an Android lock screen

**Status:** proposed, 2026-12-02

## Context
`KeyguardManager` looks up the `trust` service when it is created. Without
it, `getSystemService(KEYGUARD_SERVICE)` is null. Apps call
`isDeviceSecure()` without a null check, as every Android device has the
service. Markor, for example, ended when its new-file dialog built its
password store.

Andruna has no Android lock screen: Windows locks the PC. An Andruna app
runs on the signed-in user's desktop.

## Decision
The system server registers a `trust` service for a device without an
Android lock screen. It answers:

- **`isDeviceSecure`: false.** No Android PIN, pattern or password is set.
  Apps then do not offer to bind keys to the user's authentication, which
  Andruna's keystore does not support.
- **`isDeviceLocked`: false.** The app's window is on the unlocked
  desktop.
- **`isTrustUsuallyManaged`, `isActiveUnlockRunning`, `isInSignificantPlace`:
  false.** There are no trust agents.
- **Trust listeners and device-locked state listeners: accepted, never
  called.** The state does not change.

Every other method is a report from the lock screen and takes Android's
unsupported path (ADR 0052).

## Consequences
- Amended by ADR 0169: `isDeviceSecure` is true while Windows Hello can
  verify the user (a Windows Hello PIN is set up), and keys bound to the
  user's authentication are supported.
- `KeyguardManager` exists, and apps that check for a secure lock screen
  run. They see a device without one.
- Locking Windows is not shown to apps as a locked device. Android also
  does not tell running apps about the keyguard unless they ask. If
  Andruna follows Windows' lock state later, the answers change and the
  listeners start being called.
