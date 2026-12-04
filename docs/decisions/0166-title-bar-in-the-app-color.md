# 0166 - The title bar in the app's color

**Status:** accepted, 2026-12-04 (maintainer decision)

Amends [ADR 0163](0163-app-window-below-the-title-bar.md) ("Title bar
color") and [ADR 0031](0031-freeform-window-configuration.md) (Caption).

## Context
Since ADR 0163 the title bar is drawn by the compositor above the app's
window, always in the Windows style (Mica, light or dark). On a phone the
status bar above an app usually has the app's color, and many apps look
cut off from their own top bar under a gray caption. The compositor could
already draw a caption color (`WindowSpec::caption_color`); nothing set it.

## Decision
- **Default on.** A task window's title bar takes the app's color. The
  color is, in order: the resumed activity's status bar color
  (`Window.setStatusBarColor` or the theme's `android:statusBarColor`) when
  it is opaque; else the theme's primary color (`colorPrimary`, which
  Android's `TaskDescription` falls back to, and `colorPrimaryDark` through
  themes that point `statusBarColor` at it) when opaque; else the Windows
  style. Transparent and translucent status bars (edge to edge) fall back.
- **Where it comes from.** The activity reports its colors to the activity
  task service as Android does (`setTaskDescription`, also called on each
  `setStatusBarColor`). The service sends sysd
  `@andruna caption <package> <RRGGBB|->` when the resumed activity, or a
  newly created one, changes the color; reports of a package within 50 ms
  are coalesced into one, the last color winning. sysd sets it with
  `Compositor::set_caption_color`; the same color again does nothing.
- **Contrast.** The title text, the back button and the bottom bar glyphs
  are black or white, whichever has the higher WCAG 2 contrast ratio with
  the color (at least 4.5:1 for every color). DWM's caption buttons follow
  the same choice through the window's dark mode attribute, so their
  glyphs, hover, pressed and close-red states are Windows' own. Right to
  left and maximized windows are unchanged.
- **Setting.** The manager's Settings page has "Title bar in the app's
  color" (on). It is stored in `system\window-settings.txt` as
  `titlebar=app|windows`, next to the window size choices (ADR 0109). sysd
  looks at the file's time every 500 ms and applies a change to open
  windows; a new window reads it when it opens.
- **Starting window.** The install resolves the launcher theme's
  `statusBarColor` (else `colorPrimary`), light and night, into
  `starting-window.txt` (`caption=`, `caption.night=`, ADR 0165). The
  launcher's starting window and sysd's task window start with it, so the
  hand-over and the app's first report show the same color.
- **The app is told nothing.** No inset, configuration or appearance flag
  changes (ADR 0163 stands); this is Windows-side presentation only.

## Consequences
- Most apps get a title bar that matches their top bar; apps that draw edge
  to edge with a transparent status bar and no opaque primary color keep
  the Windows style.
- The setting turns the whole feature off, back to the look of ADR 0163.
- One stat of the settings file every 500 ms while sysd has windows.
- A theme color reached only through a color state list or a drawable is
  not resolved at install; the window then starts in the Windows style and
  takes the color when the app reports it.
- `setTaskDescription`'s label and icon still do not reach the window
  (docs/plan/quality-debt.md).
