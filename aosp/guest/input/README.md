# Guest stage `input`

Andruna's own guest programs for the system input services (ADR 0054):

- `inputd/inputd.cpp`: `andruna_inputd`, which serves `input` and
  `input_method` to the framework through Binder and delivers the IME
  text sysd sends to the focused editor's `IRemoteInputConnection`.
- `tests/`: `input_service_test`, an app with an editor for the host
  tests in `crates/andruna-sysd/tests` (`input_services.rs`,
  `ime_uid.rs`).
- `input_verifier.cpp`, `kernel_configs.cpp`: libinput pieces the stage
  builds.

These are new programs, not changes to AOSP sources, so they carry no
`defined(ANDRUNA)` gates; AOSP itself is not patched by this stage.

## The IME channel

sysd and `andruna_inputd` share one sequenced-packet descriptor
(`--ime-fd`). Every message starts with the compositor's header
(`crates/andruna-compositor/src/wire.rs`): `u32` length, `u16` kind,
`u16` version (1), `u32` sequence; integers are little-endian.

| Kind | Direction | Body | Meaning |
| --- | --- | --- | --- |
| 3 | sysd to inputd | `u8` op (1 composing, 2 commit, 3 finish), `i32` cursor, `i32` target start, `i32` target end, `u32` n, n bytes UTF-8 | IME text of one of sysd's own task windows, for the editor that has the input connection. A commit with a non-zero sequence is acknowledged with kind 0x41. |
| 0x40 | sysd to inputd | none | The keyboard layout's key character map overlay (`--kcm`) was replaced: reload it and tell the devices-changed listeners. |
| 0x41 | inputd to sysd | none | The editor ran the commit whose sequence is in the header (its `getTextBeforeCursor` probe completed). |
| 0x42 | sysd to inputd | `u32` uid, then the body of kind 3 | IME text of an app-owned window (ADR 0172). Given only to an input connection that a process of that uid started (the calling uid of `startInputOrWindowGainedFocus`); otherwise dropped. A commit is acknowledged with 0x41 or refused with 0x44. |
| 0x43 | inputd to sysd | none | After every `startInputOrWindowGainedFocus`: the uid whose editor has the input connection, in the sequence field (`0xFFFFFFFF`: none). |
| 0x44 | inputd to sysd | none | The commit of kind 0x42 with this sequence was not given to any editor: none of its uid has the input connection. |

`andruna_inputd`'s ready line on standard output says what it supports:
`INPUTD_READY devices=<n> acks=1 uid=1`. `acks=1`: kind 0x41. `uid=1`:
kinds 0x42 to 0x44; sysd sends no text of app-owned windows to an
`andruna_inputd` without it (`crates/andruna-sysd/src/ime/channel.rs`).
The text itself is never logged.

## Checking a change

```
cargo xtask guest-check --stage input
gh workflow run guest-farm.yml --ref <branch>
```
