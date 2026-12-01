# 0108 - More windows per task: a surface of their own in the task window

**Status:** proposed, 2026-12-02

## Context
An activity's window draws into its task window's main surface
([ADR 0085](0085-window-surfaces-without-surfaceflinger.md)). Apps also
show other windows in the same task: dialogs (`TYPE_APPLICATION`),
popups, menus and spinners (`TYPE_APPLICATION_PANEL` and the other
sub-window types, attached to a parent window), each with its own
ViewRootImpl, HWUI renderer and `relayout`. Until now only the first
window shown got a surface; the others laid out and drew nothing. On
Android, WindowManagerService computes each window's frame and
SurfaceFlinger stacks their layers in the task.

The compositor already composes several surfaces per task window, each at
a z order and position, and hands each to the app process on the window
channel by id (ADR 0047, ADR 0055).

## Decision
- **One surface per further window, in the same task window.** The window
  service computes a further window's frame with the framework's
  `WindowLayout.computeFrames` (the code WindowManagerService and
  ViewRootImpl's local layout use), inside the task window's bounds and
  insets; a sub-window is laid out against its parent window's frame
  (`attrs.token`). It asks sysd for a surface
  (`@andruna surface <token> <package> <z> <opaque|translucent> <rect>`),
  sysd adds it to the task window with `Compositor::add_app_surface` and
  answers its id; `relayout` returns a `SurfaceControl` with that id, as
  for the main surface, and Andruna's view natives give the window that
  surface's `ANativeWindow`.
- **Z order** is the order windows are first shown, above the main
  surface (0): a popup shown from a dialog is above the dialog.
- **Surface insets.** The surface is the frame grown by the window's
  `surfaceInsets` (a dialog's shadow), and ViewRootImpl draws the content
  at their offset, as SurfaceFlinger positions such a layer.
- **Translucency.** A window whose pixel format has alpha
  (`PixelFormat.formatHasAlpha`) gets a translucent surface: the
  compositor tells the app's producer in the surface's `Attach` message
  (`translucent`), and the swap chain presents premultiplied alpha.
  Other surfaces, the main one included, ignore alpha, as SurfaceFlinger
  does for opaque layers.
- A new frame moves and resizes the surface (`surface-layout`); hiding or
  removing the window removes it (`surface-remove`). sysd accepts these
  only for surfaces it added to that package's task window.

## Consequences
- Dialogs, popups and menus are drawn over the activity, at their
  frames, with their shadows and rounded corners.
- Input still reaches only the task window's main InputChannel: a
  further window gets its own channel and hit testing in a later step
  (recorded in docs/plan/quality-debt.md until then).
- `FLAG_DIM_BEHIND` draws no dim layer; window animations and
  `TYPE_APPLICATION_OVERLAY`/system windows are not composed.
- The window channel's `Attach` message gains a field; both sides ship
  together.
