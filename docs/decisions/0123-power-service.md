# 0123 - The power service: wake locks and the PC's power state

**Status:** proposed, 2026-12-02

## Context
`Context.getSystemService(POWER_SERVICE)` needs both `power` and
`thermalservice` in servicemanager; without them it answers null and apps
that use PowerManager unconditionally stop (RetroArch in the native app
sweep: a null PowerManager in onResume). Wake locks are how apps keep the
device awake (music, downloads, games, calls); a lock the device ignores
would let the PC sleep under an app that asked it not to.
ADR 0125 added interim `power` and `thermalservice` answers (wake locks
kept but not passed to Windows, no battery saver); this ADR replaces them
and keeps 0125's `deviceidle` and low-power-standby answers.

## Decision
- **power** (andruna-services, PowerManagerService):
  - Wake locks are accepted from callers holding WAKE_LOCK (SecurityException
    otherwise, as on Android) and tracked per token until released or the
    holder dies. The strongest held level goes to sysd as
    `@andruna awake none|system|display`. sysd keeps the PC from sleeping
    for a partial lock (`ES_SYSTEM_REQUIRED`) and also keeps the display on
    for screen and full locks (`ES_DISPLAY_REQUIRED`), with
    `SetThreadExecutionState` on a thread of its own. The user can still
    put the PC to sleep, as an Android user can still press power.
  - Supported levels: partial, screen dim, screen bright, full. Proximity
    (no proximity sensor), doze and draw are not
    (`isWakeLockLevelSupported` false).
  - The device is interactive while Andruna runs (when Windows sleeps, the
    apps sleep with it); no device idle (doze) modes.
  - Power save mode is Windows' battery saver (energy saver), from sysd's
    `power` control line (`GetSystemPowerStatus`: AC or battery, the
    battery level, saver). Battery saver is supported when the PC has a
    battery; apps cannot change it (Windows owns it).
  - Sustained performance mode: unsupported (framework-res).
- **thermalservice**: Android's answers without a thermal HAL: status
  none, no temperatures or cooling devices, headroom unknown (NaN).

## Consequences
- PowerManager exists for apps; wake locks have their real effect on the
  PC. Visible to apps: isInteractive true, power save mode following
  Windows, the supported wake lock levels.
- Not done: the power state is read when the system server starts
  (changes are not followed yet), the battery level is not yet given to
  BatteryManager (ACTION_BATTERY_CHANGED), and wake locks are not
  attributed to apps in a UI.
- Tests: `crates/andruna-sysd/src/power.rs` unit tests (power line, wake
  flags) and `tests/native_app.rs` (an app's partial wake lock: sysd's
  `power_awake` goes to system while held, back to none after release).
