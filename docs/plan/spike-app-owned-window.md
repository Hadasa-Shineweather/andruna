# Spike: the app's window owned by the app process

Status: open, started 2026-12-04. Results go to
`docs/plan/spike-results/S9-app-owned-window.md`.

## Why

Today every app's top-level window is created by sysd (medium integrity),
and the app process (`andruna-app`) runs in an AppContainer at low
integrity. A WebView2 host window that the app adopts as a child of that
window loses every mouse press: at the press, the task window gets
`WM_ACTIVATE` with `WA_INACTIVE` and Chromium cancels the press, so only the
release reaches the page. A manual test proved the cause is the integrity
difference between the child and its top-level. The same adopted host works
when both windows have the same integrity; see
`crates/andruna-webview/tests/appcontainer.rs`, `click_control.rs` and
`tests/webview-activity/real-click.ps1` on branch `p6-ogenplay-dialog-2`.

The candidate fix is to let the app process own its top-level window, inside
its AppContainer, so that the window, the app and its WebView share one
integrity level. The maintainer's goals, in order: keep the isolation, then
the best memory and input latency. This spike answers whether the window can
live in the AppContainer without losing what Andruna offers today, and at
what cost.

## Parts

Each part is one agent and one branch. All of them build standalone test
programs or tests; none of them changes shipped behaviour.

| Part | Where | Branch | Question |
| --- | --- | --- | --- |
| A | main PC | `spike/aow-webview-click` | Does a WebView2 child of a top-level window created inside the same AppContainer take a real click? |
| B | main PC | `spike/aow-latency-memory` | Input latency and memory: today's path against a window owned by the app process |
| C | main PC | `spike/aow-design` | What moves out of sysd, what sysd must still broker, and the size of the work |
| D | second PC | `spike/aow-windows-features` | Which Windows features a top-level window inside an AppContainer keeps |

## Working on a PC without the toolchain

Part D's code and the release notes task below can be written on a PC
without Rust or llvm-mingw. Pushing a branch with an open pull request runs
`.github/workflows/ci.yml` on Windows runners, which compiles, lints and
runs the tests; use `gh pr checks --watch` and `gh run view --log-failed` as
the build loop. Install the toolchain only if it is quick on that PC. Items
that need a desktop and a person (Part D items 2, 5, 6 and 8) are run later
on the main PC from the code you push: write each as a test or example with
a one-line command, and list the commands in the pull request.

### Release notes for 0.1.0-alpha.2 (second PC, after Part D's code)

`docs/release/RELEASE_NOTES-0.1.0-alpha.2.md` and its Hebrew twin
`RELEASE_NOTES-0.1.0-alpha.2.he.md` exist. Bring both up to date with
everything merged to `main` since they were last edited (`git log` on
`main`, the merge commits name each feature and its ADR), and update
`docs/user/en/status.md` and `docs/user/he/status.md` to match. User-facing
text: plain language, Hebrew written natively, not translated word by word.
Only claim what a merged test or a report shows. Branch
`docs/alpha2-notes`, draft pull request, do not merge.

## Part D (second PC)

Write a small standalone test program, for example
`crates/andruna-compositor/examples/aow_probe.rs` or a new test in
`crates/andruna-compositor/tests/`. It creates a top-level window of the
kind the compositor creates today (`crates/andruna-compositor/src/sys/win.rs`
and `shell.rs`: DirectComposition content, `WS_EX_NOREDIRECTIONBITMAP`,
custom caption, per-monitor DPI v2). Run that program inside a package-style
AppContainer: reuse `crates/andruna-sysd/src/appcontainer/` (`launch`) the
way `crates/andruna-webview/tests/appcontainer.rs` does. Then check each item
below, automatically where possible:

1. **Painting and Mica.** DComp content, a D3D11 device and a swap chain
   present; DWM Mica backdrop, dark mode and the caption color attribute
   (`DwmSetWindowAttribute`).
2. **Activation.** The window can come to the foreground when the process
   that launched it allows it (`AllowSetForegroundWindow` from the medium
   integrity launcher); `SetForegroundWindow` from inside.
3. **Taskbar.** Its own taskbar button with the right icon and
   AppUserModelID (`SHGetPropertyStoreForWindow`); jump list if available.
4. **Input from Windows.** `WM_POINTER` with `EnableMouseInPointer`, touch,
   pen, keyboard, wheel.
5. **Text input.** TSF/IMM32 with the Hebrew keyboard and an IME: does the
   window get composition and committed text?
6. **Drag and drop from Explorer.** An OLE `IDropTarget` registered by the
   low-integrity window: does a file dragged from Explorer (medium) drop?
   Also drag out of the window.
7. **Clipboard.** Read and write text and an image.
8. **Snap layouts and maximize.** `WM_NCHITTEST` returning `HTMAXBUTTON`
   shows the snap flyout; maximize and restore.
9. **Messages from sysd.** A medium-integrity process (stand in for sysd)
   can send and post to the window (`SendMessage`, `PostMessage`), and the
   low-integrity window cannot send to the medium one unless allowed
   (`ChangeWindowMessageFilterEx`).
10. **Accessibility.** Narrator and UI Automation see the window (the
    existing `uia.rs` provider).
11. **Notifications and shell.** Anything in `shell.rs` or `toast.rs` that
    fails from the AppContainer.

For each item record: works, works with a broker (and what sysd would have
to do), or does not work, and the evidence (log line, screenshot path, error
code).

Rules for real input on the second PC: items 2, 5, 6 and 8 may need a person
or real input. Prefer UI Automation and `PostMessage`. Use `SendInput` only
on that PC, only when the probe window is verified to be under the point
and in the foreground, and never while someone uses the PC without asking
them first. Where a person is needed, write a short manual step (one line
per action) in the results and ask the person at that PC.

## Rules for every part

- Read `AGENTS.md` first and follow it: English in the repository, no em or
  en dashes, commit messages describe the change only and never mention AI,
  no references to other projects, permissive third-party code only, every
  `unsafe` with a `// SAFETY:` comment.
- Toolchain: Rust with the `x86_64-pc-windows-gnullvm` target and
  llvm-mingw at `C:\tools\llvm-mingw\bin` on `PATH` (see
  `docs/spec/08-build-test-ci.md`). WebView2 Runtime is part of Windows 11.
- Do not build guest stages (AOSP) for this spike. Parts A and D need none;
  part B uses `cargo xtask fetch-guest` and `stage-dev` only if it measures
  today's path with a real app.
- `cargo fmt` and `cargo clippy -D warnings` on the gnullvm target.
- Measure, do not estimate, wherever the question asks for a number, and
  say how it was measured.
- Push the branch and open a draft pull request against `main` titled
  `Spike S9 part <X>: <question>`. The body holds the results table and the
  evidence. Do not merge.

## Decision this feeds

With A to D answered, the maintainer decides between:
1. the app process owns its window (this spike's candidate);
2. a WebView broker process at the window's integrity (draft ADR 0170 on
   branch `p6-ogenplay-dialog-2`);
3. something else the results point to.
