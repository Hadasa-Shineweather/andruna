# First public preview: release checklist

What must be true before Andruna 0.1.0 is published as the first public
preview (roadmap phase 4). Each row has its status on main as of
2026-12-02 (main at `f06f524`) and a footnote with the evidence. The
maintainer closes each phase and decides the release.

Status words: **Done** (evidence on main), **Partial** (some of the
criterion has evidence, the rest is named), **Not done**, **Decision**
(the maintainer decides).

## Summary

Since the last version of this checklist (main at `7327c0c`), main gained
what makes the preview an app runner: activities draw into real Windows
windows (`2b48840`, ADR 0085, 0086), dialogs and popups with their own
surfaces and input (`213432d`, ADR 0108), window sizes with a phone
portrait default, per-app presets and remembered placement, every window
resizable (`9f0040d`, ADR 0109, 0110), `SurfaceView` and `TextureView`
(`e561532`, `ad32351`, ADR 0120), keyboard and Hebrew text in a real
window (`fe077da`), broadcasts and alarms (`e749c17`, ADR 0104, 0105),
the Android keystore for apps (`a578efd`), lx file locks (`a4a55a9`),
an honest no-audio service (ADR 0106) and okhttp on the boot class path
(ADR 0111). The app sweep: 13 of 14 F-Droid apps open their window, run 8 s
and survive a tap, a stroke and typing; Diary needs a WebView (`ee7b8a7`,
docs/plan/phase3/app-sweep.md).

The release candidate: the signed two-architecture installer built from
`2498431` with farm outputs of main's newest runs (R1), every binary
signed and timestamped; its x64 payload, laid out as installed with a
private data root, opens Editor and 2048 from F-Droid to their first frame
(R5). The user docs and release notes describe what a user sees now (R7,
R9).

After that build, main gained sound through WASAPI (`57b4f03`, ADR 0114,
0115; no microphone, MediaPlayer for audio files only), translation of
arm64 libraries on x64 (`d5c83a6`, ADR 0118, 0119; not yet reachable from
an installed app, whose native libraries are not loaded), clear data and
uninstall dropping the app's notifications, alarms, jobs and shortcuts
(`4bfa0b8`) and GLUtils for GLSurfaceView apps (`f06f524`). The user docs
and release notes describe `f06f524`; the installer numbers are still
those of the first candidate, which has none of these. Windowed memory is
measured (R16). The next candidate (RC2) waits for WebView, app native
libraries, power and Wi-Fi on main.

## Phase 2: headless framework and system server

| # | Exit criterion | Status | Evidence |
| --- | --- | --- | --- |
| 2.1 | sysd with servicemanager and Binder over shared memory | Done (x64 and ARM64) | [^p2-1] |
| 2.2 | A test APK is installed (parsed, verified, dex2oat) | Done (x64 and ARM64) | [^p2-2] |
| 2.3 | Its Activity reaches `onResume` headless | Done: from the installed product in CI on x64 and ARM64 (end-to-end test, run 46730768625), and in local runs on x64 | [^p2-3] |
| 2.4 | Binder round trip meets its target (under 20 us) | Done with the default (adaptive) spinning: p50 about 6 to 7 us. Spinning now stops when calls are sparse, and idle costs no CPU (ADR 0102). Not met without spinning: p50 about 21 us on a light load, 21 to 28 us on a loaded machine. Measured on a loaded x64 machine only | [^p2-4] |

## Phase 3: windows, graphics and input

| # | Exit criterion | Status | Evidence |
| --- | --- | --- | --- |
| 3.1 | HWUI draws through ANGLE into a DirectComposition window | Done: activities draw into real Windows windows through HWUI, ANGLE and the compositor; dialogs and popups get their own surfaces; `SurfaceView` and `TextureView` content shows | [^p3-1] |
| 3.2 | Freeform resize with configuration changes | Done: every window resizable; resizable apps get configuration changes at the new size, others keep their size (centered or scaled down); phone portrait default, presets, remembered placement | [^p3-2] |
| 3.3 | Mouse, touch, keyboard, IME (Hebrew) | Done: keyboard, Hebrew layout and committed text reach an EditText in a real window; taps and strokes through a synthetic touch screen reach apps in the sweep | [^p3-3] |
| 3.4 | Several pure-Java open-source apps usable end to end | Done on x64: 13 of 14 apps draw, run 8 s and survive input, 6 visibly respond; Diary needs WebView. Not run on ARM64; input scripts per app not written | [^p3-4] |

## Phase 4: desktop product preview

| # | Exit criterion | Status | Evidence |
| --- | --- | --- | --- |
| 4.1 | Installer | Done: per user, both architectures, runtime, system root and the Android framework included (the framework's boot image extension written at install), signed, end to end in CI on x64 and ARM64 | [^p4-1] |
| 4.2 | `andruna-launch` | Done: starts sysd and the app, uninstall entry; reports a refused start in a Windows dialog | [^p4-2] |
| 4.3 | Start menu | Done: shortcut per launcher activity with icon and AppUserModelID; removed with the app and with Andruna | [^p4-3] |
| 4.4 | Manager app (library, app page, settings) | Done, plus Diagnostics (now with the keystore's data protection status); clear cache and clear data through sysd, window size presets; checked end to end with a real app (Notally from F-Droid) on a private sysd: install dialog, library, app page, open, clear cache and data, window preset, uninstall of the running app. GPU preference says "not available yet" | [^p4-4] |
| 4.5 | Notifications | Done on x64 (local runs): an app's notification reaches the manager's bridge to Windows notifications, toasts show as bubbles over the app's window; the installed product carries the framework. Resource icons show the Andruna logo | [^p4-5] |
| 4.6 | Clipboard | Partial: done in development builds on x64: an app's activity (no window) copies and pastes Hebrew through the system server's `clipboard` service, sysd's broker and the real Windows clipboard (local run, not in CI). The installed product now carries the framework; not re-run in a windowed app | [^p4-6] |
| 4.7 | File pickers | Partial: done in development builds on x64: an app's activity asks for a document, the picker is answered through sysd's dialog queue, and the app reads it through the documents provider (local run, not in CI); the Windows file dialog itself is tested from sysd to the manager. The installed product now carries the framework; not re-run in a windowed app | [^p4-7] |
| 4.8 | AppContainer isolation on | Done: every app process in its own AppContainer, no fallback; capabilities from granted permissions; network access follows INTERNET (ADR 0100), loopback stays within the package (ADR 0101) | [^p4-8] |
| 4.9 | Crash dialog and diagnostics | Done | [^p4-9] |
| 4.10 | Spikes S6 and S7 done | Done (written results) | [^p4-10] |
| 4.11 | First public preview | This checklist | |
| 4.12 | Android keystore (not a roadmap criterion; data apps keep on the PC) | Done: apps use the AndroidKeyStore provider through the system server's keystore2 service and sysd (AES-GCM encrypt and decrypt, EC P-256 sign and verify, list, delete; another app cannot see the keys), keys in the TPM or the software provider, removal at uninstall with data, all tested; `FEATURE_HARDWARE_KEYSTORE` is not reported | [^p4-12] |

## Release items

| # | Item | Status | Evidence |
| --- | --- | --- | --- |
| R1 | Installer built from main at the release commit, both architectures, signed and timestamped; signer and timestamp verified | Done for the first release candidate `2498431` (243.4 MiB); RC2 to be built when WebView, native libraries, power and Wi-Fi are on main | [^r1] |
| R2 | Signing certificate Windows trusts (today a self-signed certificate: SmartScreen warns) | Decision | [^r2] |
| R3 | SHA-256 of the installer published with the release | Not done (the user docs ask users to compare it) | [^r3] |
| R4 | Symbol archives of the release build kept (not published in the installer) | Written for the release candidate (x64 113.1 MiB, ARM64 114.0 MiB); to be kept with the release | [^r4] |
| R5 | End-to-end test green on the release installer, x64 and ARM64 | Partial: the release candidate's x64 payload opens Editor and 2048 to their first frame with a private root; the installer itself not run here (it registers per-user entries); the e2e workflow not run on this commit | [^r5] |
| R6 | Isolation stated honestly to users (04-security.md) | Done: user docs, Permissions and isolation, Privacy (network access and app keys) | [^r6] |
| R7 | User docs in English and Hebrew, matching the product | Done, without screenshots; status, requirements and release notes updated 2026-12-02 for apps in windows | [^r7] |
| R8 | Screenshots in the user docs (01-product.md asks for them) | Not done | [^r8] |
| R9 | Release notes | Draft: [RELEASE_NOTES-0.1.0-preview.md](RELEASE_NOTES-0.1.0-preview.md) | |
| R10 | Third-party notices complete for everything in the installer (ART, ANGLE, ICU, the system root, .NET, Windows App SDK) | To verify against the staged files | [^r10] |
| R11 | Version in `ui/Directory.Build.props` is 0.1.0 | Done | [^r11] |
| R12 | Product name check (trademarks, domains) | Decision (open question 13) | [^r12] |
| R13 | An issue tracker for problem reports (the user docs link to the repository's GitHub issues) | Decision: enable issues, or change the link | [^r13] |
| R14 | Outside contributions: the CLA is a draft | Decision before accepting contributions (not needed for the release itself) | [^r14] |
| R15 | Phase 1 closed by the maintainer (evidence on x64 and ARM64; Linux comparison of the lx suite open) | Done: phases 1 and 2 closed by the maintainer on 2026-12-01 (docs/plan/roadmap.md) | [^r15] |
| R16 | Memory requirement measured | Done on x64 with apps in their windows: sysd (with the compositor), servicemanager and andruna_inputd about 49 MiB private working set, the system server 127 MiB, Notally 170 MiB and 2048 201 MiB with their windows; one app 345 to 377 MiB in all, commit about 0.9 GB. Two apps at once and ARM64 not measured. Proposed: minimum 8 GB, recommended 16 GB | [^r16] |

## Open questions for the maintainer

1. Which commit is the release: RC2 after WebView (`p6-webview2`), app
   native libraries, power and Wi-Fi are on main, as planned?
2. Signing certificate for the public installer (R2).
3. System requirements: measured with apps in their windows (R16,
   [memory.md](../plan/phase4/memory.md)). Proposed minimum 8 GB and
   recommended 16 GB of RAM, and at least 1 GB of free disk. Also: once an app was opened, sysd and
   the system server keep running until sign-out (the system server is a
   host process sysd does not stop with the last app); the requirements
   page says so. Decide whether the system server should stop when the
   last app ends.
4. Issue tracker (R13).
5. The privacy page promises that anything that sends data in later
   versions will be off until the user turns it on (from 01-product.md
   M-5). Confirm.

## Evidence

[^p2-1]: [docs/plan/phase2/binder.md](../plan/phase2/binder.md) "What exists"
    (broker, sysd starts servicemanager); [ADR 0066](../decisions/0066-shared-memory-on-pagefile-sections.md);
    [docs/plan/phase4/e2e.md](../plan/phase4/e2e.md) step 2 (the installed sysd
    runs servicemanager and andruna_inputd) and "In CI on x64 and ARM64"
    (run 46259222311).
[^p2-2]: [docs/plan/phase2/pkg.md](../plan/phase2/pkg.md) "Goals and status";
    e2e.md step 3 (three packages installed with dex2oat, `oat\x86_64` and
    `oat\arm64`).
[^p2-3]: Merge `f43d40d`;
    [docs/plan/phase2/headless-activity.md](../plan/phase2/headless-activity.md)
    "Verified" and "Numbers" (`cargo test -p andruna-sysd --test headless`,
    `test_apk_activity_reaches_on_resume`: StartPackage to
    `activity_resumed` 1.4 to 2.9 s cold, 0.5 to 1.1 s with the system
    server running). Run again for this checklist on main `7327c0c` with
    the farm's stages of run 46710121175 (2026-12-01, x64: passed; StartPackage to `activity_resumed` 1.7 s cold, 0.73 s with the system server running; and twice more with the memory holds of R16). The test is not
    in a CI workflow, and the framework stages are not run on ARM64 with
    it. Not in the installed product: the installer's runtime stages do
    not include the framework (`.github/workflows/installer.yml`, stages
    art, angle, gles, input), so an installed sysd refuses the framework
    entry (e2e.md step 5).
[^p2-4]: binder.md, libbinder and raw protocol tables (p50 6.7 to 9.9 us
    with spinning, 26.6 to 38.4 us without; "Heavily loaded", before ADR
    0102). Also "Wake-ups, CPU and the spin default (ADR 0102)": four
    wake-ups per round trip, CPU per call for back-to-back and sparse
    calls, idle CPU. Target in
    [docs/spec/05-performance.md](../spec/05-performance.md).
[^p3-1]: Merges `2b48840` (ADR 0085, 0086), `213432d` (ADR 0108),
    `e561532` and `ad32351` (ADR 0120); app-sweep.md "Windowed sweep 1".
    Earlier: [docs/plan/phase3/hwui.md](../plan/phase3/hwui.md) "Part 3",
    "Verification" (`hwui_scene --window` in an app process; CI run
    46237004872 on x64 and arm64) and "What is not done";
    the graphics JNI in libhwui.so (ADR 0076) is what the headless activity
    uses in `bindApplication`; [docs/plan/phase2/headless-activity.md](../plan/phase2/headless-activity.md)
    "Next" (the decor view and the window natives).
[^p3-2]: Merges `213432d` (resize with configuration changes) and `9f0040d`
    (ADR 0109, 0110). Earlier: [docs/plan/phase3/display-config.md](../plan/phase3/display-config.md)
    "Verification" (`tests/display_events.rs`, `tests/activity.rs`,
    `framework_configuration_changes_decide_relaunch_or_on_configuration_changed`,
    `tests/choreographer.rs`; CI framework run 46538349934 on x64 and
    arm64) and "Not done" (delivery to a live activity);
    [docs/plan/phase3/compositor-in-sysd.md](../plan/phase3/compositor-in-sysd.md)
    "Tests"; ADR 0031, 0087, 0088.
[^p3-3]: Merge `fe077da` (keyboard, Hebrew layout and committed text reach an
    EditText in a real window); app-sweep.md "Interaction smoke run"
    (synthetic touch screen). Earlier: [docs/plan/phase3/input-framework.md](../plan/phase3/input-framework.md)
    "Verification" (`tests/input_framework.rs`, `input_services`: Hebrew
    layout, composition and commit), "The framework side" (`cargo test -p
    andruna-app --test run framework_input`: keys, touch, mouse through the
    framework's `InputEventReceiver`; CLICK and TEXT in widgets not
    checked) and "Not done in this round"; ADR 0053, 0054.
[^p3-4]: [docs/plan/phase3/app-sweep.md](../plan/phase3/app-sweep.md)
    "Interaction smoke run 2" and "Merge check on farm outputs" (8abcccc,
    every guest stage from the farm; merged in `ee7b8a7`); arm64 not run.
[^p4-1]: The framework: [docs/plan/phase4/e2e.md](../plan/phase4/e2e.md)
    "The framework in the installer (2026-12-01)" (installer 239.8 MiB,
    installed 605.6 MiB on x64, install 26.3 s x64 and 35.7 s ARM64 in CI;
    the headless test APK reaches onResume from the installed product);
    ADR 0043's amendment.
    [installer/README.md](../../installer/README.md); e2e.md "Goals and
    status", "What works end to end" (38 steps, x64 signed) and "In CI on
    x64 and ARM64" (run 46259222311, unsigned). Stages:
    `.github/workflows/installer.yml` (`stages: art,angle,gles,input`).
[^p4-2]: crates/andruna-launch (`host_failed` in `res/strings.en.txt` and
    `res/strings.he.txt`); app-lifecycle.md "Tests" (`cargo test -p
    andruna-launch`); pkg.md "Uninstall entry"; e2e.md step 5.
[^p4-3]: pkg.md "Start menu shortcuts" (ADR 0034); e2e.md steps 3, 7 and 8.
[^p4-4]: [ui/README.md](../../ui/README.md) "Pages"; `dotnet test
    ui/tests/Andruna.Manager.Tests`; e2e.md step 6 (screenshots of library
    and app page against the installed sysd); branch `p4-manager-real-apps`
    (`crates/andruna-sysd/tests/app_data.rs`, `tests/packages.rs`
    `clear_cache_and_clear_data`, the manager driven through UI Automation
    against a private sysd instance); branch `p4-clear-data-followups`
    (`crates/andruna-sysd/tests/package_reset.rs`; `tests/manager-e2e`,
    also a CI step); data protection status:
    [docs/plan/phase4/keystore.md](../plan/phase4/keystore.md) "Done".
[^p4-5]: Merge `2a85b1e`; ui/README.md "Notifications" (ADR 0033);
    [ADR 0096](../decisions/0096-notification-service.md) (the service,
    toasts; `crates/andruna-sysd/tests/notification.rs`: the test APK
    creates a channel and posts a notification with a PNG icon and a
    content intent, every field of sysd's NotificationPosted checked;
    passed locally on 2026-12-01 with the framework of farm run
    46700613128, 1.4 s from start to the event), ADR 0097 (pending
    intents). Not run again for this checklist.
[^p4-6]: Merge `a55b96d`;
    [docs/plan/phase4/clipboard-and-files.md](../plan/phase4/clipboard-and-files.md)
    "The Java side" and "Verification" (`--test clipboard`, `--test
    broker`, `python java/services/build.py --test`, the system server with
    sysd in `--test clipboard_files`: `broker_connected`) and "Not done";
    ADR 0073, 0089, 0090. From an app: `cargo test -p andruna-sysd --test clipboard_files`
    (`copy_paste_and_open_a_document_from_an_app`) passed on main
    `7327c0c` (2026-12-01, x64, local, an unlocked desktop, the stages of
    R16): the activity reached `onResume` (8.2 s cold), copied Hebrew text
    with ClipboardManager and read it back through the Windows clipboard,
    asked for a document with ACTION_OPEN_DOCUMENT, got its content URI in
    `onActivityResult` (answered through sysd's dialog queue as the manager
    would) and read the document's Hebrew text through the ContentResolver.
    The app has no window, so the test gives it the clipboard focus (a
    stand-in for its window having the focus). Not in CI, not on ARM64,
    not in the installed product (no framework in the installer).
[^p4-7]: clipboard-and-files.md "Verification" (`--test documents`,
    `RealSysdPickerTests`, `WindowsFileDialogTests`, `uri_grants`) and
    "Not done" (document queries need the `CursorWindow` natives); ADR
    0074, 0090. From an app: as in [^p4-6].
[^p4-8]: crates/andruna-sysd/src/appcontainer/mod.rs (module docs: "nothing
    falls back to running outside the container"; `capabilities_for`);
    app-lifecycle.md "What runs" (token SID checked); e2e.md step 5 on x64
    and ARM64; [docs/spec/04-security.md](../spec/04-security.md);
    ADR 0007, 0035, 0036. Network: merge `7327c0c`, ADR 0100 and 0101,
    `crates/andruna-sysd/tests/appcontainer_network.rs` (probes through
    lx in real package containers). Brokered camera, microphone and
    location wait for phase 6.
[^p4-9]: ui/README.md "Crash dialog" and "Diagnostics" (ADR 0070);
    app-lifecycle.md (AppCrashed event); [docs/plan/phase4/symbols.md](../plan/phase4/symbols.md)
    (crash frames, `cargo xtask symbolize` reads a problem report).
[^p4-10]: [docs/plan/spike-results/S6.md](../plan/spike-results/S6.md)
    (ADR 0069, 0070); [docs/plan/spike-results/S7.md](../plan/spike-results/S7.md)
    (ADR 0035, 0036; arm64 not run in S7 itself, AppContainer start on
    ARM64 shown by e2e.md in CI).
[^p4-12]: Merges `a8ef498` and `a033238`;
    [docs/plan/phase4/keystore.md](../plan/phase4/keystore.md) "Done"
    (`crates/andruna-keystore` tests, `tests/tpm.rs` on Intel PTT,
    `crates/andruna-sysd/tests/keystore.rs`, `tests/remove.rs`,
    `crates/andruna-sysd/tests/keystore_app.rs` end to end from two apps)
    and "The system server's service" (branch `p4-keystore-java`); ADR
    0091, 0092.
[^r1]: Release candidate, 2026-12-02: `installer\build.ps1 -SkipRustBuild`
    on main `2498431` (Rust built with `cargo xtask build --release` for
    x64 and arm64), guest stages from main's newest farm runs (fetch-guest
    `--branch main`: art, angle, gles, input, hwui, framework-java,
    framework), andruna-services.jar built from the same commit, NSIS
    3.11, signing thumbprint EBAE118B2C6434273890DE749EC457C34FE1A882.
    `C:\dev\andruna\out\installer\Andruna-0.1.0-setup-arm64-x64.exe`,
    255256968 bytes (243.4 MiB), SHA-256
    937BE0AC439EF9303DD8BCBC70A05E5792D5DDD6B9ECA5FC6AB2F19C6AE1DA2D;
    staged x64 402.6 MiB, arm64 417.6 MiB; build 7.0 min after the Rust
    build (9.7 min for both architectures). Signatures checked with
    `Get-AuthenticodeSignature` over the installer and every .exe and
    .dll of both staged payloads: 505 files, 19 signed with the
    thumbprint and timestamped, 486 signed by their vendor, 0 unsigned.
    Earlier: e2e.md "Sizes" (final signed two-architecture installer 184.4 MiB)
    and "What works end to end" (signatures of 10 binaries checked, x64);
    installer/README.md "Signing".
[^r2]: installer/README.md "Signing" (a self-signed development certificate
    makes `Get-AuthenticodeSignature` report `UnknownError`);
    [docs/spec/08-build-test-ci.md](../spec/08-build-test-ci.md#code-signing).
[^r3]: docs/spec/04-security.md "Supply chain and updates" (a SHA-256
    published with the release); docs/user/en/install.md step 2.
[^r4]: installer/README.md "Symbol archive"; symbols.md (ADR 0063; CI
    artifact `symbols`). Release candidate: `out\symbols\Andruna-0.1.0-symbols-x64.zip`
    and `-arm64.zip` in the build worktree.
[^r5]: Release candidate, x64, this PC: the staged x64 payload copied to a
    scratch folder (402.6 MiB, 4.7 s), `andruna-sysd --prepare-runtime`
    (boot image 4.6 s, framework extension 14.9 s; installed size 613.7
    MiB), then `cargo xtask app-sweep --runtime <folder> --stage window
    --survive 10` with its private instance and data root: Editor 1.98
    (onResume 5.7 s, first frame 7.3 s at 618x1421, the phone portrait
    default, system server start included) and 2048 1.4.2 (onResume
    2.4 s, first frame 4.3 s) reach their first frame and run 10 s. The
    NSIS installer was not run (it would register per-user entries next
    to the maintainer's installed product). Earlier: e2e.md "In CI on x64
    and ARM64".
[^r6]: docs/spec/04-security.md "Honest limits, stated to users";
    [docs/user/en/permissions-and-isolation.md](../user/en/permissions-and-isolation.md);
    [docs/user/en/privacy.md](../user/en/privacy.md) "What network access
    apps get" and "App keys and app data on your disk" (merges `a8ef498`,
    `7327c0c`).
[^r7]: [docs/user/en/README.md](../user/en/README.md),
    [docs/user/he/README.md](../user/he/README.md); every page cites its
    sources in hidden comments.
[^r8]: docs/spec/01-product.md "User-facing text". Screenshots exist as
    test outputs (`ANDRUNA_SCREENSHOTS`, e2e artifacts) but are not
    committed.
[^r10]: [THIRD_PARTY_NOTICES](../../THIRD_PARTY_NOTICES); the installer
    stages the file next to the manager (ui/README.md "Third-party
    notices"). Not checked file by file for this checklist.
[^r11]: ui/Directory.Build.props (`<Version>0.1.0</Version>`);
    installer/README.md (installer name from that version).
[^r12]: [docs/open-questions.md](../open-questions.md) #13.
[^r13]: docs/user/en/reporting-problems.md links
    `https://github.com/abaye123/andruna/issues`.
[^r14]: [CLA.md](../../CLA.md) ("Status: draft"); [LICENSING.md](../../LICENSING.md).
[^r15]: [docs/plan/phase1/README.md](../plan/phase1/README.md) "Status";
    [docs/plan/roadmap.md](../plan/roadmap.md) (phase 1 active).
[^r16]: [docs/plan/phase4/memory.md](../plan/phase4/memory.md) "Apps
    with a window" (2026-12-02: the release-candidate payload of `2498431`
    with a private root, `cargo xtask app-sweep --stage window --survive
    45` on Notally and 2048, sampled from outside; graphics memory is not
    in the private working set). Earlier: the headless test with
    `ANDRUNA_MEMORY_HOLD_SECS`;
    docs/user/en/requirements.md.
