# 0054 - Interim input and input method services

**Status:** proposed, 2026-11-28 (phase 3, input into the framework; the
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
    `getInputDeviceIds`, `getKeyCharacterMap`;
  - `input_method`: `addClient`, `startInputOrWindowGainedFocus` (the
    input connection is taken from the binder objects at the end of the
    call, so the `EditorInfo` before it does not need to be parsed yet).
  Every other method replies `EX_UNSUPPORTED_OPERATION` (Android's
  unsupported behavior) and is counted in the log, as the spec asks.
- **Inputs from the compositor:** device descriptions as a text file
  (`andruna_compositor::input::devices::to_config`), the layout overlay
  as a `.kcm` file, and an IME channel: a sequenced-packet pipe (ADR 0053)
  carrying the compositor's IME events in its window-channel wire format.
- **IME text** becomes one-way `IRemoteInputConnection` calls on the
  focused editor: composition as `setComposingText(text, 1)`, commit as
  `commitText(text, 1)`, end as `finishComposingText()`.

## Consequences
- Apps get real device information and the user's keyboard layout
  through the framework's normal path, and Hebrew text from Windows input
  methods reaches the editor, without waiting for the system server.
- The service is replaced, method by method, when sysd's Rust services
  land; the device text and the IME channel stay as the compositor's
  interface.
- Open until the framework runs in app processes: the input connection's
  session id (the header of each call; 0 now) must be the one the app's
  `RemoteInputConnectionImpl` expects, which comes with the
  `InputBindResult` the service returns through the client; caret
  positions inside a composition need `setSelection`; and
  `startInputOrWindowGainedFocus` should read the `EditorInfo` (input
  type, IME options) for the TSF input scope.
