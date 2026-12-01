# Phase 3: display, vsync and configuration changes in the framework

**Status:** 2026-11-29, branch `p3-display-config` (on
`p2-headless-activity`). Decisions:
[ADR 0087](../../decisions/0087-display-events-for-choreographer.md)
(display events for Choreographer) and
[ADR 0088](../../decisions/0088-display-service-and-configuration-changes.md)
(the display an app sees, configuration changes of its window), both
proposed. Builds on [compositor.md](compositor.md),
[compositor-in-sysd.md](compositor-in-sysd.md) and
[headless-activity.md](../phase2/headless-activity.md).

## What works

```
 app process (andruna-app --compositor)          sysd
 Choreographer / DisplayEventReceiver
   nativeInit ─ __andruna_display_events_open ─► window channel: OpenDisplayEvents
                                                  compositor: pipe pair, end duplicated
   guest socket (hostsock) ◄──────────────────── DisplayEvents {handle}
   scheduleVsync ── 'next' record ─────────────► display event server
   Looper callback ◄── libgui Event (vsync,       ticks of the compositor clock,
                       frame timelines)           paced to the window's monitor

 system server                                   sysd / compositor
   attachApplication → launch
     @andruna activity <attributes> ───────────► Compositor::set_activity (fixed size
                                                 for non-resizable, minimum size)
     ◄──── task-display, task-config ─────────── the window's monitor and configuration
   LaunchActivityItem (global + window override)
 user resizes / moves the window:
     ◄──── task-display (another monitor) ─────── Event::Display
     ◄──── task-config <changes> ──────────────── Event::Configuration
   ConfigChanges: ActivityConfigurationChangeItem (onConfigurationChanged)
                  or ActivityRelaunchItem; ConfigurationChangeItem on a monitor change
     @andruna configured ... ──────────────────► logged (activity_configured)
```

- **andruna-compositor `display_event`**: libgui's
  `DisplayEventReceiver::Event` (224 bytes, layout asserted), the request
  records, `Pacing` (one-shot and rate requests, per-display periods),
  `DisplayEventServer` (one vsync subscription while anyone waits, 12
  ticks of grace, one reader thread per connection). The compositor opens
  connections for its windows, follows monitor changes (mode change
  record), closes them with the window. `Compositor::set_activity` applies
  manifest attributes to an open window; `Event::Display` now carries the
  monitor's size and refresh period.
- **andruna-app**: `__andruna_display_events_open` (`src/display.rs`),
  registered before the guest starts.
- **Framework natives**: `aosp/guest/view/display_event_receiver.cpp`,
  `android.view.DisplayEventReceiver` on the display event socket,
  registered in libandroid_runtime (`framework_natives.cmake`).
- **System server**: `display` per calling app's monitor, density per
  ADR 0031, callbacks on monitor changes; `TaskConfig` (the window's
  override configuration), `ConfigChanges` (WindowManager's relaunch
  rules), the launch with the window's configuration, configuration
  delivery, size buckets from `reportSizeConfigurations`.
- **sysd**: `wm::TaskChange` handler (configuration and display of each
  task window to the system server), `set_activity`, the new control
  lines and replies, the primary monitor's DPI measured per-monitor aware.

## Verification

Machine: Core Ultra 7 258V, Intel Arc 140V, 2880x1800 panel at 120 Hz
(150%), Windows 11 build 26300. Debug test builds.

| Test | What it shows |
| --- | --- |
| andruna-compositor unit tests (`display_event`) | Record layout against libgui's (offsets, fourcc values), round trips, requests, one-shot and continuous delivery, rate 2, a 60 Hz display on a 120 Hz clock gets every second tick, mode change on a period change, requests reaching the connection, the connection removed when the app closes it |
| andruna-compositor `tests/display_events.rs` | A real task window; the app side asks for a connection on the window channel, gets its end, then 121 frames as Choreographer requests them (one `next` per frame) while presenting into the window; every interval is one display period; rate 2 gives every second vsync; closing the window hangs the connection up |
| andruna-compositor `tests/activity.rs` | `set_activity` with a non-resizable portrait activity: the window gets its fixed portrait size; maximized it keeps its dp size; the same attributes again change nothing |
| andruna-sysd unit tests (`framework`) | `activity` and `configured` replies, `task-display` and `task-config` lines from a real `config::compute` layout, an `activity` reply always answered (`none` without a task window) |
| andruna-app `tests/run.rs` `framework_configuration_changes_decide_relaunch_or_on_configuration_changed` | In ART with the framework (13 checks, `tests/framework/src/ConfigChangesCheck.java` compiled with the services' `ConfigChanges` and `TaskConfig`): merged configuration, nothing for an equal one, a window move delivers without relaunch, portrait resize relaunches without `configChanges` and calls onConfigurationChanged with them, resources unused, size buckets (within: no relaunch; across: relaunch), a 200% monitor relaunches for density unless handled, a non-resizable activity in its fixed size does not relaunch |
| andruna-app `tests/choreographer.rs` | `ChoreographerFrames.java` in an app process with the window channel: the framework's Choreographer (or, without the graphics natives that DisplayManagerGlobal needs, a DisplayEventReceiver driven as Choreographer drives it) for 240 frames; asserts the frame interval from the vsync events is the monitor's period, no frame comes faster than it, the median frame time interval is one period while the compositor clock ticks every period (whole periods, at most the clock's measured mean, where it skips ticks), vsync ids increase. Needs this branch's libandroid_runtime (the farm's framework stage) |
| Services | `java/services/build.py` compiles and dexes with the framework's classes |
| JNI | `display_event_receiver.cpp` compiled `-fsyntax-only -Wall -Wextra` for `x86_64-linux-android37` against the sysroot and AOSP headers; the full build is the farm's framework stage |

## Numbers

| Measurement | Result |
| --- | --- |
| Opening a display event connection (request on the window channel to the end in the app) | 0.34 to 1.36 ms (7 runs; 7 and 34 ms once each, while other agents built) |
| Frame intervals with one request per frame, presenting into the window, 121 frames | 120 of 120 intervals one period: median and mean 8.333 ms at 120 Hz (5 of 6 runs; one run had one doubled interval, mean 8.403 ms) |
| Vsync time to the record read in the app | median 0.55 to 0.61 ms |
| `setVsyncRate(2)` | median 16.667 ms |
| Without presenting (desktop idle, dynamic refresh rate) | median 8.333 ms, but one stall of 290 to 520 ms per 2 s (the compositor clock stops ticking for the idle desktop); an app that draws presents |
| Configuration check program (13 checks) in ART, debug andruna-app | 0.33 s per run |

Choreographer in an app process (`tests/choreographer.rs`, release
andruna-app, the framework natives the farm built for this branch,
framework run 46290202078; DisplayEventReceiver mode, since the run has no
libhwui.so for DisplayManagerGlobal's ColorSpace):

| Where | Result |
| --- | --- |
| This machine, 120 Hz panel, first run (2026-12-01) | 240 vsyncs, frame interval 8.333 ms (from the records), median frame time interval 8.333 ms, min 8.333 ms; mean 16.4 ms with stalls up to 267 ms; 4 frame timelines, ids increasing |
| Same, three later runs, the desktop's compositor clock itself measuring 29.9 / 61.8 / 36.5 ms per tick (memory under 2 GB free, other builds running) | frame interval 8.333 ms; median 25.0 / 16.7 / 8.3 ms (whole periods, following the clock) |
| CI x64 and arm64 (windows-latest, windows-11-arm, WARP, 64 Hz virtual display; clock measured 21.0 and 23.7 ms) | 240 vsyncs, frame interval 15.625 ms, median 31.25 ms, min 15.62 ms, ids increasing, 4 timelines; the assertion then required one period, the test now compares with the clock as above |
| CI framework run 46538349934 (2026-12-01), x64 | passed: frame interval 15.625 ms, median 15.625 ms, mean 21.2 ms, min 15.61 ms over 240 frames (clock measured 23.2 ms); arm64: frame interval 15.625 ms, median 31.25 ms (two periods; clock measured 22.1 ms); the configuration decisions passed on both |

The display event path itself (Rust, `tests/display_events.rs`) gave 120
of 120 intervals of one period on this machine on 2026-11-29, and on the
CI arm64 runner (15.625 ms period) 48 intervals of one period, 65 of two,
7 longer: there the runner's clock and WARP drawing skip ticks.

## Not done

- **End to end with a launched activity**: the launch and change paths
  run in the system server, but an activity with a window does not reach
  onResume yet (headless-activity.md: ViewRootImpl needs SurfaceControl,
  input natives and HWUI). The decisions are tested on the framework's
  classes; the delivery of `ActivityConfigurationChangeItem` and
  `ActivityRelaunchItem` to a live activity is not.
- **HWUI's AChoreographer** (render thread): libgui's
  `DisplayEventReceiver` still asks for SurfaceFlinger; a libgui patch
  onto the same host function and records (ADR 0087).
- Choreographer in CI depends on the runner's compositor clock; the test
  reports "skipped" where it does not tick.
- The framework's Choreographer class itself (not only the receiver it
  uses) needs libhwui.so in the ART root for DisplayManagerGlobal; the
  headless test stages it, the andruna-app tests do not yet.
- Per-window refresh rate requests (`setFrameRate`, frame rate
  overrides), multiple modes per monitor, HDR: not reported.
- A window on a monitor whose rate changes without moving (dynamic
  refresh rate): the vsync records follow the per-frame period, the
  `display` service keeps the mode's nominal rate.
- arm64: CI only.
