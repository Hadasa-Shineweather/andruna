# 0153 - A location chosen by hand reaches listening apps at once

**Status:** proposed, 2026-12-03

## Context
The location service in the system server asks sysd for each registered
listener or pending intent at the registration's interval (ADR 0136).
When the user chooses a location by hand (the manager's app page, the
permission dialog, or the window's location indicator of ADR 0145), an app
that listens with a long interval kept its old position until the next
interval, up to the minutes an app may ask for. `getCurrentLocation` was
already served at once.

## Decision
- sysd tells the system server when a manual location is set or cleared:
  a `LocationChanged` notice on the broker channel (kind `0x03C2`, `str`
  package, empty when the choice is for every app). The location service
  in sysd calls a change sink after it stored the choice; the broker
  channel being served sets the sink (a new channel replaces the old one).
  An invalid location changes nothing and sends nothing.
- On the notice, the system server's location service asks sysd again at
  once for that package's registrations (every package's when empty), with
  their provider state, and delivers the answer even within the request's
  minimum distance: the user's choice is news.
- `sendExtraCommand` stays as Android answers it (ADR 0142): permission
  checks, then nothing, because Windows' position takes no extra commands.
  The binder method returns nothing, and `LocationManager.sendExtraCommand`
  returns true on Android as well.

## Consequences
- A listener gets the chosen location within a second instead of at its
  next interval. tests/location-app checks this with a ten-minute
  listener, and checks that the same listener gets nothing without a
  change.
- No other change of position is pushed: positions from Windows still
  arrive at each registration's interval.
- The codecs in Rust and Java and the broker golden file have the new
  kind.
- Not covered: apps that get positions only through Google Play
  services' fused location client. DirGo is one. Its location helper calls
  `FusedLocationProviderClient` only, and it uses `LocationManager` for
  GNSS status, `isProviderEnabled` and `sendExtraCommand`. Binding to
  `GoogleLocationManagerService` fails, and the app never falls back, so
  its map stays at 0, 0. Such apps need the location part of microG
  (tier 1, phase 7, ADR 0004), backed by this location service. Andruna
  does not imitate Google Play services.
