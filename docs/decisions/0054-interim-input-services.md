# 0054 - Interim input and input method services

**Status:** proposed, 2026-11-28, amended 2026-11-29 (phase 3, input into the framework; the
maintainer delegated the decision and reviews it)

## Context
The framework's `InputManager` asks the system `input` service for the
input devices (`getInputDeviceIds`, `getInputDevice`, with each device's
`KeyCharacterMap`), and `InputMethodManager` tells the `input_method`
service which editor has focus (`startInputOrWindowGainedFocus`, with the
editor's `IRemoteInputConnection`); the input method then edits through
that connection. The components spec puts Windows-facing services in Rust
behind the Rust AIDL backend, inside sysd. Neither a Rust Binder service
library nor sysd's system server exists yet, while libbinder and libinput
run as guest ELF. The compositor already produces the devices, the key
character map overlay of the Windows layout (Hebrew included) and the IME
composition and commit events.

## Decision
- **One guest process, `andruna_inputd`,** started by sysd as the
  `system` uid, registers `input` and `input_method` with servicemanager.
  It is C++ on libbinder and libinput, so parcels the framework reads with
  libinput (the `KeyCharacterMap` inside `InputDevice`) are written by the
  same code.
- **Hand-written `onTransact` for the methods the app side needs,** with
  transaction codes generated at build time from the framework's `.aidl`
  files (declaration order, explicit codes honored), and the parcels the
  generated Java proxies read and write:
  - `input`: `getVelocityTrackerStrategy`, `getInputDevice`,
    `getInputDeviceIds`, `getKeyCharacterMap`,
    `registerInputDevicesChangedListener` (InputManagerGlobal calls it
    before its first device query and throws if it fails), and
    `setPointerIcon` (answers false: the icon is not shown yet, so the
    hover path of every view does not throw);
  - `input_method`: `addClient`, `startInputOrWindowGainedFocus` (the
    input connection is taken from the binder objects at the end of the
    call, so the `EditorInfo` before it does not need to be parsed yet).
    The client gets `setActive(true)` when its window takes the focus and
    `onStartInputResult` with `InputBindResult.NO_IME`
    (`ERROR_NO_IME`), what Android's service answers when no Android
    input method is installed: the text comes from the Windows input
    method, so no input method session is bound.
  Every other method replies `EX_UNSUPPORTED_OPERATION` (Android's
  unsupported behavior) and is counted in the log, as the spec asks.
- **Inputs from the compositor:** device descriptions as a text file
  (`andruna_compositor::input::devices::to_config`), the layout overlay
  as a `.kcm` file, and an IME channel: a sequenced-packet pipe (ADR 0053)
  carrying the compositor's IME events in its window-channel wire format.
- **IME text** becomes one-way `IRemoteInputConnection` calls on the
  focused editor: composition as `setComposingText(text, 1)` (0 when the
  caret is before the text), commit as `commitText(text, 1)`, end as
  `finishComposingText()`. The header's session id is 0, which is right
  for this design: `RemoteInputConnectionImpl` starts at 0 and advances
  only in `invalidateInput` on a bound input method session; without
  one the framework falls back to `restartInput`, a new connection that
  starts at 0 again.
- **sysd owns the process and the IME channel** (`andruna_sysd::input`):
  it starts andruna_inputd right after servicemanager when the binary is
  in the system root, writes the device text for the primary display and
  the overlay of the current layout, and forwards the task windows' IME
  events. A keyboard layout change from the compositor replaces the
  overlay file and sends a reload message (kind 0x40 on the same
  channel); andruna_inputd reloads the map, gives the devices with a key
  character map a new generation and calls the registered listeners'
  `onInputDevicesChanged`, as Android does.

## Consequences
- Apps get real device information and the user's keyboard layout
  through the framework's normal path, and Hebrew text from Windows input
  methods reaches the editor, without waiting for the system server.
- The service is replaced, method by method, when sysd's Rust services
  land; the device text and the IME channel stay as the compositor's
  interface.
- Open until the framework runs in app processes: caret positions inside
  a composition need `setSelection` with the editor's absolute offsets;
  `startInputOrWindowGainedFocus` should read the `EditorInfo` (input
  type, IME options) for the TSF input scope; pointer icons need a
  compositor cursor API; `InputMethodManager` queries of the installed
  input methods (`getEnabledInputMethodList` and the like) still reply
  unsupported.
