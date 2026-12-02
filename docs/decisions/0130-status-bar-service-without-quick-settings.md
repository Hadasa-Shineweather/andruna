# 0130 - A status bar service without a quick settings panel

**Status:** proposed, 2026-12-02

## Context
Apps with a quick settings tile (a `TileService`) call
`TileService.requestListeningState` when the tile's state changes, for
example the Clock app when its stopwatch starts.
`StatusBarManager.requestTileServiceListeningState` calls the
`statusbar` service without a null check, as every Android device has
one. Andruna registered no `statusbar` service, so the call threw a
`NullPointerException` in the app, and Clock ended when its stopwatch
started.

Andruna's desktop has no system UI with a quick settings panel. App
tiles are not shown anywhere yet.

## Decision
- The system server registers a `statusbar` service for a device whose
  system UI has no quick settings panel.
  - `requestTileServiceListeningState` is accepted. No panel shows the
    tile, so the service binds nothing, as on a device whose panel does
    not show that tile.
  - Every other method takes Android's unsupported path (ADR 0052):
    disabling bars, expanding panels and `requestAddTile`. An app that
    asks to add a tile gets the proxy's default answer.

## Consequences
- Apps with tiles run. Their tiles are not listed or shown. If Andruna
  ever shows app tiles (for example in the manager), this service starts
  binding them.
- An app that relies on `onStartListening` for its tile gets no calls,
  as on a device where the user did not add the tile.
