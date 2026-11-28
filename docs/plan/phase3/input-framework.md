# Phase 3: input into the framework

**Status:** 2026-11-28, branch `p3-input-framework`. Builds on
[compositor.md](compositor.md) (translation of Windows input to Android
events, the key character map overlay, the IMM/TSF bridge) and the window
channel of [gl-in-apps.md](gl-in-apps.md). Decisions:
[ADR 0053](../../decisions/0053-inputchannel-on-message-pipes.md)
(`InputChannel` on message-mode pipes) and
[ADR 0054](../../decisions/0054-interim-input-services.md) (interim
`input` and `input_method` services). Both are proposed.

## What works

```
 compositor (sysd)                         app process (guest)
   Win32 messages -> input::pointer/keys
   InputChannelPublisher                    lx socket (hostsock bridge)
     InputMessage KEY/MOTION/FOCUS ──pipe──►  libinput InputChannel
                                              InputConsumer: batching,
                                              resampling at frame time
     Reply::Finished, Timeline  ◄──pipe────   sendFinishedSignal,
                                              sendTimeline
   IME events (IMM/TSF)
     ──IME pipe──► andruna_inputd            Binder
                    input_method  ──────────► IRemoteInputConnection
                                              setComposingText/commitText/
                                              finishComposingText
                    input  ◄────────────────  InputManager: device ids,
                                              InputDevice (+ KeyCharacterMap)
```

- **libinput as guest ELF** (`python aosp/tools/build_guest.py input`,
  stage `input` on top of stage `binder`): `libinput.so` from
  frameworks/native/libs/input with InputTransport (InputChannel,
  InputPublisher, InputConsumer, InputConsumerNoResampling, Resampler),
  Input, InputDevice, KeyCharacterMap, KeyLayoutMap, VirtualKeyMap,
  VelocityTracker, VelocityControl and their helpers, libui-types'
  Transform/Rect/Region, the inputconstants and InputChannelCore AIDL
  types, input flags at their defaults. Left out, with reasons in
  `aosp/guest/input/input.cmake`: the Rust parts (InputVerifier replaced by
  an accepting verifier, KeyboardClassifier), the TensorFlow Lite motion
  predictor, DisplayTopologyGraph, statsd atoms, kernel configs. The
  system root gets `usr/keylayout/Generic.kl`, `usr/keychars/Generic.kcm`
  and `Virtual.kcm`, and `bin/andruna_inputd`.
- **InputChannel semantics end to end.** `andruna-seqpacket`: one duplex
  message-mode pipe per channel. In a guest process the end is an lx
  `SOCK_SEQPACKET` socket (`andruna_lx::hostsock`): `send`, `recv`,
  `poll`, `epoll`, `fcntl(O_NONBLOCK)`, end of file and hang-up behave as
  for a socket pair, so libinput's `InputChannel` runs unmodified. The end
  reaches the app as `SurfaceMessage::InputChannel {handle}` on the window
  channel (`Compositor::offer_input_channel`, taken with
  `producer::Connection::take_input_channel`), as an inherited handle
  (`andruna-elf --host-fd`), or through Binder (andruna-binder-device
  passes these descriptors as their pipe).
- **InputMessage in Rust** (`andruna_compositor::inputmsg`): every struct
  of `InputTransport.h` with compile-time offset and size assertions
  matching Android's `StructLayout_test.cpp` (2472-byte message, 144-byte
  pointer, 304-byte single-pointer motion body), `PointerCoords` bits in
  `BitSet64` order (axis 0 is the most significant bit), sizes checked as
  `InputMessage::isValid`. Motion events with history are published one
  message per sample with one event id, so the consumer batches and
  resamples them; the window transform is the identity and the raw
  transform carries the window's position (`getRawX`). The publisher keeps
  the wait queue (`pending`, `oldest_pending_ns`), turns `FINISHED` into
  latencies and passes `TIMELINE` on.
- **Compositor routing.** A window with an `InputChannel` sends key,
  motion and focus events there; IME events go out as `Event::Input` for
  the input method service; replies come out as `Event::InputReply`.
- **Devices and key character map** (`andruna_compositor::input::devices`,
  `input::kcm::for_windows_layout`): virtual keyboard (-1), keyboard (1),
  mouse (2), touchscreen (3), pen (4) with their sources and motion
  ranges for the display size; the overlay generated from any Windows
  layout by its identifier (Hebrew: `0000040D`).
- **System services** (`andruna_inputd`, ADR 0054), registered with
  servicemanager as `system`:
  - `input` (IInputManager): `getVelocityTrackerStrategy`,
    `getInputDevice`, `getInputDeviceIds`, `getKeyCharacterMap`;
  - `input_method` (IInputMethodManager): `addClient`,
    `startInputOrWindowGainedFocus` (takes the editor's
    `IRemoteInputConnection`);
  - every other method of both: `EX_UNSUPPORTED_OPERATION`, counted in
    the log.
  Transaction codes are generated from the `.aidl` files of the pinned
  tag (`aosp/guest/input/aidl_codes.py`). IME events arrive on an IME
  pipe in the window-channel wire format and become one-way
  `setComposingText(text, 1)`, `commitText(text, 1)` and
  `finishComposingText()` calls with the Java proxy's parcels.

## Verification

Machine: Intel Core Ultra 7 258V, Windows 11 build 26300, target
`x86_64-pc-windows-gnullvm`; guest x64.

| Test | What it shows |
| --- | --- |
| `cargo test -p andruna-seqpacket` (8) | Message boundaries (empty, 5000 bytes), timeout, peer close, a send while a receive waits on the same end, shutdown waking a receiver, non-blocking send reporting full and keeping order, handle round trip, round trip time |
| `cargo test -p andruna-lx --lib hostsock` (3) | A guest socket talking to the pipe, poll states, hang-up when the remote end closes, the pipe closing when the guest closes, round trip through the bridge |
| `cargo test -p andruna-compositor --lib` (inputmsg, input_channel, devices, wire) | Layout and sizes, key and motion round trips (two pointers, three samples, raw transform, NaN cursor for touch), every truncation of a motion refused, bad pointer counts, bad timelines; publisher: finished per sequence number with latency, timeline, unknown sequence numbers, closed peer; device table and its text form; the new wire message |
| `tests/input_framework.rs` | **Rust dispatcher against libinput's InputConsumer in a guest process** under andruna-elf: focus; keys through Generic.kcm plus the overlay generated from the Windows Hebrew layout (A: ש U+05E9, T: א U+05D0, comma: ת U+05EA, Shift+A: 'A', 1, space); touch down, a move with three samples consumed as one batch with history at the next frame and resampled, a second pointer down and up, up; `getRawX` with the window offset; mouse hover, down with the primary button, button press, up; finished signals for every sequence number; the first event's timeline; the consumer disposing on hang-up after the channel closes |
| `tests/window.rs` input_channel_carries_input_messages | Through the compositor thread: `offer_input_channel` on the window channel, the app side takes the handle, posted `WM_KEYDOWN`/`WM_KEYUP` arrive as `InputMessage` keys (`KEYCODE_A`, scan code 30), finished replies come back as `Event::InputReply`, a surrogate-pair `WM_CHAR` stays an IME commit for the input method service |
| `cargo test -p andruna-sysd --test input_services` | sysd's broker and servicemanager, andruna_inputd as `system`, `input_service_test` as an app: ids -1 1 2 3 4; every `InputDevice` parcel read to its end in Java order; the keyboard's `KeyCharacterMap` read with `KeyCharacterMap::readFromParcel` types ש unshifted and 'A' with Shift; touchscreen and mouse ranges; a missing device is null; an unimplemented method replies -7; `startInputOrWindowGainedFocus` registers the editor; Hebrew composition (שָ), commit (שלום) and finish arrive as one-way calls with the text |
| `cargo test -p andruna-binder-device` | Unchanged and passing (the descriptor passing path for these sockets is in place; a Binder round trip of an `InputChannel` descriptor waits for the window manager) |

## Numbers

Release build, 190 key events one at a time after warm-up:

| Measurement | Result |
| --- | --- |
| Publish (compositor) to `InputConsumer` in the guest to its finished signal back in the compositor | median 39 to 42 us, p90 53 to 58 us, p99 106 to 136 us (three runs) |
| The same in a debug build | median 47 to 58 us |
| Pipe round trip between two threads (`andruna-seqpacket`) | 13 us |
| Pipe to lx socket to pipe round trip (bridge threads) | 25 us |
| Posted key message through the compositor thread to the `InputMessage` at the app's end | 0.08 to 0.8 ms (three runs, includes the window's message loop; the compositor's earlier figure for the same path to an `Event` was 0.36 ms) |
| Message sizes | key 104 bytes, one-pointer motion 312 bytes, finished 24 bytes, timeline 32 bytes (Android's) |

## The framework side (origin/p2-framework)

When libandroid_runtime grows its input JNI, it links `libinput.so` from
stage input and registers, unmodified: `android_view_InputChannel.cpp`
(the parcelled `InputChannelCore` carries the socket descriptor),
`android_view_InputEventReceiver.cpp` and `android_view_InputEventSender.cpp`
(InputConsumer on the app's Looper), `android_view_KeyEvent.cpp`,
`android_view_MotionEvent.cpp`, `android_view_KeyCharacterMap.cpp`,
`android_view_InputDevice.cpp`, `android_view_VelocityTracker.cpp`. The
window manager's `IWindowSession.addToDisplay` then returns the
compositor's `InputChannel` end in its reply (the descriptor travels
through Binder as its pipe). `InputManagerGlobal` and
`InputMethodManager` find `input` and `input_method` in servicemanager.

## Not done in this round

- **The IME session.** The app's `RemoteInputConnectionImpl` ignores calls
  whose header session id is not its current one; that id comes with the
  `InputBindResult` the service returns through `IInputMethodClient`
  (not implemented yet). The calls use session 0 now.
- **`EditorInfo`** is skipped (the connection is found from the end of
  `startInputOrWindowGainedFocus`); reading it gives input type and IME
  options for the TSF input scope and the touch keyboard.
- **Caret inside a composition**: `setComposingText` places the cursor
  after the text; the caret position the IME reports needs a
  `setSelection` with the editor's absolute composition start.
- **sysd wiring**: sysd does not start andruna_inputd yet (it starts
  servicemanager); the compositor is still a library with a test host,
  so the per-task `offer_input_channel` and the IME pipe are connected by
  tests. Starting it from sysd's system root is the next step, with the
  device text and overlay written from the compositor's
  `Event::KeyboardLayout`.
- **Display ids, hmac, verification**: events carry display 0 and an
  empty hmac (`verifyInputEvent` is unsupported).
- **arm64** guest build of stage input is not run yet (x64 only, as stage
  binder).
