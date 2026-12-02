# 0125 - Services for device features Andruna does not have

The `location` part is superseded by ADR 0136 (Windows' location, and a
location chosen by hand).

**Status:** proposed, 2026-12-02 (branch `p3-app-sweep-wide`). The
`power` and `thermalservice` part is an interim answer, superseded by
ADR 0123 (wake locks through Windows' execution state, battery saver)
when it lands; those services live in their own files so it replaces
them whole.

## Context
The wide app sweep (docs/plan/phase3/app-sweep.md) found apps that end at
start because `getSystemService` returned null for a service the system
server does not register: `appwidget`, `location`, `search`,
`wallpaper`, `launcherapps`, `device_policy`, `power`, `thermalservice`
and `deviceidle`. Android devices do lack some of these features, and
Android has an answer for each absence (no providers, location off,
wallpaper not supported). Apps handle those
answers; they do not handle a null manager. Returning made-up data
instead (a fake position, a widget host that shows nothing) would break
the compatibility policy's honesty rule.

## Decision
The system server registers each service with the answer of an Android
device that has the service but not the feature:
- `appwidget`: no widget host; no widget is bound (`getAppWidgetIds` is
  empty), updates to unbound ids do nothing, pinning is not supported.
- `location`: location is off and there are no providers. Requests for
  updates are refused with Android's "provider does not exist"
  IllegalArgumentException. Windows' location service is connected later,
  with its consent prompt.
- `search`: no searchable activities are indexed and there is no global
  search app (`getSearchableInfo` is null).
- `wallpaper`: wallpapers are not supported for apps
  (`isWallpaperSupported` is false, no wallpaper colors).
- `launcherapps`: the launcher activities of the installed packages,
  read from their manifests; change listeners are kept but not called
  yet.
- `device_policy`: an unmanaged device: no admins, no device or profile
  owner, no policies; `lockNow` is refused as for a caller that is not an
  admin; storage encryption is inactive (ADR 0092).
- `power`: the PC is in use: interactive, no battery saver, no doze, no
  low-power standby. Wake locks are accepted and kept, but do not keep
  Windows from sleeping yet (when Windows sleeps, the apps are suspended
  with it); recorded in docs/plan/quality-debt.md.
- `thermalservice`: no throttling, no temperatures, no headroom forecast
  (NaN); PowerManager needs the service to exist.
- `deviceidle`: there is no doze or app standby, so every app is
  answered as exempt from battery optimizations
  (`isIgnoringBatteryOptimizations` is true).

The package manager also answers `queryIntentServices`, `resolveService`
and `queryIntentActivities` from the intent filters of the installed
packages' manifests (Media3 finds an app's own media session service
this way).
Every other method of these interfaces takes Android's unsupported path
and is counted as a missing function.

## Consequences
- Apps that check for these features find them absent and go on; the
  sweep's next blockers in those apps become visible.
- Apps that require location (a GPS dashboard, an egg timer that asks for
  the GPS provider without checking) still stop, with Android's own
  exception: that is the honest result until location is connected.
- Each answer changes when the feature is implemented (a widget host,
  Windows location, searchable indexing); each such change needs its own
  decision.
