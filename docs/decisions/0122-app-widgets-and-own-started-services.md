# 0122 - No placed app widgets, own started services, manifest component states

**Status:** proposed, 2026-12-02

## Context
The app sweep's use stage found three answers apps rely on that the system
server did not give:
- `getSystemService(APPWIDGET_SERVICE)` was null because no `appwidget`
  service was registered. Every phone has one, so apps call
  `AppWidgetManager` without a null check. Currency crashed in `onPause`
  when it updated its widgets.
- `startService` was not implemented, so Coffee's toggle did nothing.
- `getComponentEnabledSetting` and `getServiceInfo` were unsupported, and
  WorkManager and Activity Launcher ask for them.

Andruna's desktop hosts no app widgets yet. Processes are started only for
activities, not for another package's service.

## Decision
- **`appwidget`** is the widget service of a desktop where the user placed
  no widgets:
  - `getAppWidgetIds` and `getAppWidgetIdsForHost` return no ids;
    `getAppWidgetInfo` and `getAppWidgetOptions` return none;
  - updates of widgets and providers are accepted and change nothing,
    since no widget shows them;
  - no providers are listed, pinning is not supported, and no package may
    bind widgets.

  Every other method takes Android's unsupported path (ADR 0052).
- **Started services:** an app may start, stop and `stopSelf` its own
  services in its running process.
  - Each start delivers its intent with a new start id. A started service
    lives as long as its process.
  - `setServiceForeground` posts the service's notification as the app's
    own (with the usual POST_NOTIFICATIONS rule).
  - Starting another package's service returns null, as when the service
    is not found, and is counted as missing.
  - Implicit service intents throw, as on Android since API 21.
- **Component states:** `getComponentEnabledSetting` answers
  `COMPONENT_ENABLED_STATE_DEFAULT` (the manifest's state) for every
  component of an installed package, because no state is ever changed
  (`setComponentEnabledSetting` is not implemented). Unknown packages
  throw, as on Android.
- **Package queries:** sysd announces every installed package to the
  system server when it starts. `getInstalledPackages`,
  `getInstalledApplications`, `queryIntentActivities` and `getServiceInfo`
  answer from these packages.

## Consequences
- The `appwidget` service is the same one ADR 0125 describes: one
  implementation answers both sets of calls.
- Widget-updating apps run as on a phone without widgets placed. When the
  desktop hosts widgets, this service gets real hosts and these answers
  change.
- No process is started for a service: a started service of an app that
  is not running does not run. Cross-package service starts wait for
  process starts for services.
- Apps see every installed app in package queries. Android 11's package
  visibility filtering (`<queries>`) is not applied yet.
