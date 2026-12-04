# 0139 - System services apps ask for by name

**Status:** proposed, 2026-12-02

## Context
The compatibility scan of 63 apps (`cargo xtask compat-scan`) found
system services apps ask for with `getSystemService` that the system
server did not register. A production-path test (`tests/services-app`,
`crates/andruna-sysd/tests/system_services.rs`) that asks for each of them
showed what that meant on the current main:
- **Null managers:** `uimode`, `locale`, `batterymanager`, `role`,
  `media_metrics` (an app that does not check for null ends).
- **Exceptions:** `media_router` (MediaRouter's start read a null Wi-Fi
  display status) and `camera` (`CameraManager.getCameraIdList` threw:
  CameraManagerGlobal was not built, its AIDL was not among the framework
  sources).
- **Wrong answers:** `phone` reported a GSM phone with an unknown SIM.
- **Already fine:** `accessibility`, `layout_inflater`, `print`, `sensor`,
  `vibrator`, `vibrator_manager`, `keyguard`, `captioning`, `download`
  (query), `storage`, `usagestats`; several of them answered from the
  client side because their binder service was absent.

## Decision
The system server registers each service with the honest answer of a PC,
as a device without the hardware where the PC lacks it:
- `uimode`: a normal device (not car, desk, TV, watch); night mode follows
  Windows' app theme (the night bits of the task configuration sysd
  sends); apps cannot change the system's night mode.
- `locale`: the system locales are Windows' languages; an app's own
  locales (Android 13's per-app language) are kept by package in the
  system server's data, and the app runs with them as on Android: its
  process and activities get its own locales followed by the system's
  (with the layout direction of the first), a change is a configuration
  change of its running activities, announced to the app with
  `ACTION_LOCALE_CHANGED` (amended 2026-12-03).
- `accessibility`: no accessibility service installed or enabled; clients
  register; events go nowhere.
- `print`: no print services, no print jobs.
- `vibrator_manager`: no vibrator (`hasVibrator()` false), vibrations
  accepted and dropped.
- `batteryproperties`, `batterystats` and the sticky
  `ACTION_BATTERY_CHANGED`: the PC's battery from sysd's power line (ADR
  0123): level, AC, charging or full; a PC without a battery reports no
  battery present, on AC, level 100, status unknown.
- `media_router`: no remote routes; MediaRouter keeps its default route
  (the PC); the display manager reports Wi-Fi displays unavailable.
- `usagestats`: no usage recorded, every query empty; app standby off.
- `phone`: no telephony; `ro.vendor.api_level` 202604 (a device that
  declares each telephony sub-feature, so TelephonyManager reads the
  features, of which none is declared): phone type NONE, SIM absent, call
  state idle, mobile data off.
- `role`: no role available or held, no holders (the maintainer's option
  A); RoleManager and its AIDL are compiled into framework.jar.
- `download`: the `downloads` provider records a request and fails it at
  once (`STATUS_FAILED`, `ERROR_UNKNOWN`), telling the app with
  `ACTION_DOWNLOAD_COMPLETE`, as a download that fails.
- `camera`: the camera AIDL is compiled in, so CameraManager answers an
  empty camera list (no camera service runs), as on a device without
  cameras.
- Client-side managers over existing services (`layout_inflater`,
  `captioning`, `sensor`, `storage`, `keyguard`, `vibrator`,
  `batterymanager`, `download`) are counted as served by the scan.

## Consequences
- Managers apps ask for are non-null and answer; apps that branch on
  "no vibrator", "no telephony", "no cameras" or "no battery" take those
  branches.
- Not done, recorded in docs/plan/quality-debt.md: `media_metrics` (its
  AIDL is not in the pinned framework sources; the manager stays null,
  which media libraries check), real downloads, printing through Windows,
  Windows' assistive technology, sensors from Windows, the battery
  broadcast on change (the sticky intent is current when read).
- Verified on the production path by
  `crates/andruna-sysd/tests/system_services.rs`.
