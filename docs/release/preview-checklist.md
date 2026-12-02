# First public preview: release checklist

What must be true before Andruna 0.1.0 is published as the first public
preview (roadmap phase 4). Each row has its status on main as of
2026-12-01 (main at `7327c0c`) and a footnote with the evidence. The
maintainer closes each phase and decides the release.

Status words: **Done** (evidence on main), **Partial** (some of the
criterion has evidence, the rest is named), **Not done**, **Decision**
(the maintainer decides).

## Summary

Since the last version of this checklist (main at `6dc56d1`, 2026-11-29),
main gained the headless activity (phase 2's `onResume`, `f43d40d`),
display events and configuration change decisions (`e90e290`), the input
natives and the Java clipboard and documents services (`a55b96d`), the
Android keystore backed by the TPM (`a8ef498`, `a033238`) and network
access that follows the INTERNET permission (`7327c0c`). Run again for
this checklist on main `7327c0c` (x64, local): the headless activity, and
an app's activity copying and pasting Hebrew through the Windows clipboard
and reading a picked document; memory measured on the same path (R16).

**The installer now ships the framework** (branch `p4-installer-framework`):
an installed Andruna starts framework apps through the system server, and
the headless test APK reaches `onResume` from the installed product in CI
on x64 and ARM64. Apps still get no window. The user status page and the
release notes still describe the earlier refusal ("could not be started")
and must be updated with what a user sees now when starting a real app,
which was not checked by hand. Every phase 2 criterion has evidence. Phase 3
still waits for activities with a window, which depend on branches that
are not merged: window drawing (`p3-window-surfaces-rebuilt`), the app
sweep against the framework (`p3-app-sweep-headless`) and runtime fixes
(`p3-runtime-fixes`). Notifications and toasts (`2a85b1e`) and the
Binder latency work (`656fd71`, ADR 0102) were merged after this
checklist was first refreshed. The preview can honestly ship as "install and
manage Android apps, apps do not open yet" only if the maintainer accepts
that phases 2 and 3 are not closed.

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
| 3.1 | HWUI draws through ANGLE into a DirectComposition window | Partial: HWUI draws a scene in an app process into a compositor window (test program); not from the framework's views. Activities with a window and their surfaces: branch `p3-window-surfaces-rebuilt`, not merged | [^p3-1] |
| 3.2 | Freeform resize with configuration changes | Partial: task windows resize; the system server sends the window's configuration at launch; relaunch or `onConfigurationChanged` decisions tested on the framework's classes; Choreographer frames on the compositor's vsync; delivery to a live activity with a window not yet (needs `p3-window-surfaces-rebuilt`) | [^p3-2] |
| 3.3 | Mouse, touch, keyboard, IME (Hebrew) | Partial: Windows input reaches the framework's `InputEventReceiver` in an app process (keys, touch, mouse); Hebrew layout and IME composition reach the input services over Binder; not yet in an activity's views (needs `p3-window-surfaces-rebuilt`) | [^p3-3] |
| 3.4 | Several pure-Java open-source apps usable end to end | Not done: the sweep on main's runtime (before the headless activity) installed and compiled 14 of 14 apps, 0 of 14 reached `onCreate`. A sweep against the framework is on branch `p3-app-sweep-headless`, runtime fixes on `p3-runtime-fixes`, neither merged | [^p3-4] |

## Phase 4: desktop product preview

| # | Exit criterion | Status | Evidence |
| --- | --- | --- | --- |
| 4.1 | Installer | Done: per user, both architectures, runtime, system root and the Android framework included (the framework's boot image extension written at install), signed, end to end in CI on x64 and ARM64 | [^p4-1] |
| 4.2 | `andruna-launch` | Done: starts sysd and the app, uninstall entry; reports a refused start in a Windows dialog | [^p4-2] |
| 4.3 | Start menu | Done: shortcut per launcher activity with icon and AppUserModelID; removed with the app and with Andruna | [^p4-3] |
| 4.4 | Manager app (library, app page, settings) | Done, plus Diagnostics (now with the keystore's data protection status); clear cache and clear data through sysd, window size presets; checked end to end with a real app (Notally from F-Droid) on a private sysd: install dialog, library, app page, open, clear cache and data, window preset, uninstall of the running app. GPU preference says "not available yet" | [^p4-4] |
| 4.5 | Notifications | Partial: done in development builds on x64: an app posts a notification through the system server's `notification` service and sysd publishes it to the manager's bridge to Windows notifications; text toasts as bubbles at the bottom of the app's window (local run, not in CI). Not in the installed product, which has no framework; resource icons show the Andruna logo | [^p4-5] |
| 4.6 | Clipboard | Partial: done in development builds on x64: an app's activity (no window) copies and pastes Hebrew through the system server's `clipboard` service, sysd's broker and the real Windows clipboard (local run, not in CI). Not in the installed product, which has no framework; the focus rule waits for app windows | [^p4-6] |
| 4.7 | File pickers | Partial: done in development builds on x64: an app's activity asks for a document, the picker is answered through sysd's dialog queue, and the app reads it through the documents provider (local run, not in CI); the Windows file dialog itself is tested from sysd to the manager. Not in the installed product; document queries (`query`) not built | [^p4-7] |
| 4.8 | AppContainer isolation on | Done: every app process in its own AppContainer, no fallback; capabilities from granted permissions; network access follows INTERNET (ADR 0100), loopback stays within the package (ADR 0101) | [^p4-8] |
| 4.9 | Crash dialog and diagnostics | Done | [^p4-9] |
| 4.10 | Spikes S6 and S7 done | Done (written results) | [^p4-10] |
| 4.11 | First public preview | This checklist | |
| 4.12 | Android keystore (not a roadmap criterion; data apps keep on the PC) | Done: apps use the AndroidKeyStore provider through the system server's keystore2 service and sysd (AES-GCM encrypt and decrypt, EC P-256 sign and verify, list, delete; another app cannot see the keys), keys in the TPM or the software provider, removal at uninstall with data, all tested; `FEATURE_HARDWARE_KEYSTORE` is not reported | [^p4-12] |

## Release items

| # | Item | Status | Evidence |
| --- | --- | --- | --- |
| R1 | Installer built from main at the release commit, both architectures, signed and timestamped; signer and timestamp verified | Not done for the release commit (done for `167b7f4`) | [^r1] |
| R2 | Signing certificate Windows trusts (today a self-signed certificate: SmartScreen warns) | Decision | [^r2] |
| R3 | SHA-256 of the installer published with the release | Not done (the user docs ask users to compare it) | [^r3] |
| R4 | Symbol archives of the release build kept (not published in the installer) | Not done for the release commit | [^r4] |
| R5 | End-to-end test green on the release installer, x64 and ARM64 | Not done for the release commit (green on run 46259222311) | [^r5] |
| R6 | Isolation stated honestly to users (04-security.md) | Done: user docs, Permissions and isolation, Privacy (network access and app keys) | [^r6] |
| R7 | User docs in English and Hebrew, matching the product | Done, without screenshots; status pages updated 2026-12-01 | [^r7] |
| R8 | Screenshots in the user docs (01-product.md asks for them) | Not done | [^r8] |
| R9 | Release notes | Draft: [RELEASE_NOTES-0.1.0-preview.md](RELEASE_NOTES-0.1.0-preview.md) | |
| R10 | Third-party notices complete for everything in the installer (ART, ANGLE, ICU, the system root, .NET, Windows App SDK) | To verify against the staged files | [^r10] |
| R11 | Version in `ui/Directory.Build.props` is 0.1.0 | Done | [^r11] |
| R12 | Product name check (trademarks, domains) | Decision (open question 13) | [^r12] |
| R13 | An issue tracker for problem reports (the user docs link to the repository's GitHub issues) | Decision: enable issues, or change the link | [^r13] |
| R14 | Outside contributions: the CLA is a draft | Decision before accepting contributions (not needed for the release itself) | [^r14] |
| R15 | Phase 1 closed by the maintainer (evidence on x64 and ARM64; Linux comparison of the lx suite open) | Done: phases 1 and 2 closed by the maintainer on 2026-12-01 (docs/plan/roadmap.md) | [^r15] |
| R16 | Memory requirement measured | Done for the headless path, one app, x64: sysd, servicemanager and andruna_inputd idle about 43 MiB private working set; with the system server and one app (no window) about 387 MiB private working set and 1 GB commit; each further app about 173 MiB (estimated). Proposed: minimum 8 GB, recommended 16 GB. To measure again with an app that draws a window | [^r16] |

## Open questions for the maintainer

1. Ship the preview before phase 3's apps land, with apps that install
   but do not open? With the framework in the installer, starting an app
   now runs it without a window instead of refusing it with a reason;
   decide whether the preview ships that (`build.ps1 -NoFramework` keeps
   the refusal), and the user docs follow the decision.
2. Signing certificate for the public installer (R2).
3. System requirements: measured now (R16, [memory.md](../plan/phase4/memory.md)).
   Proposed minimum 8 GB and recommended 16 GB of RAM, and at least 1 GB
   of free disk. Confirm, or measure again once apps draw windows.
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
[^p3-1]: [docs/plan/phase3/hwui.md](../plan/phase3/hwui.md) "Part 3",
    "Verification" (`hwui_scene --window` in an app process; CI run
    46237004872 on x64 and arm64) and "What is not done";
    the graphics JNI in libhwui.so (ADR 0076) is what the headless activity
    uses in `bindApplication`; [docs/plan/phase2/headless-activity.md](../plan/phase2/headless-activity.md)
    "Next" (the decor view and the window natives).
[^p3-2]: [docs/plan/phase3/display-config.md](../plan/phase3/display-config.md)
    "Verification" (`tests/display_events.rs`, `tests/activity.rs`,
    `framework_configuration_changes_decide_relaunch_or_on_configuration_changed`,
    `tests/choreographer.rs`; CI framework run 46538349934 on x64 and
    arm64) and "Not done" (delivery to a live activity);
    [docs/plan/phase3/compositor-in-sysd.md](../plan/phase3/compositor-in-sysd.md)
    "Tests"; ADR 0031, 0087, 0088.
[^p3-3]: [docs/plan/phase3/input-framework.md](../plan/phase3/input-framework.md)
    "Verification" (`tests/input_framework.rs`, `input_services`: Hebrew
    layout, composition and commit), "The framework side" (`cargo test -p
    andruna-app --test run framework_input`: keys, touch, mouse through the
    framework's `InputEventReceiver`; CLICK and TEXT in widgets not
    checked) and "Not done in this round"; ADR 0053, 0054.
[^p3-4]: [docs/plan/phase3/app-sweep.md](../plan/phase3/app-sweep.md)
    "First results" (2026-11-29, x64, main's runtime before `f43d40d`;
    arm64 not run).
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
[^r1]: e2e.md "Sizes" (final signed two-architecture installer 184.4 MiB)
    and "What works end to end" (signatures of 10 binaries checked, x64);
    installer/README.md "Signing".
[^r2]: installer/README.md "Signing" (a self-signed development certificate
    makes `Get-AuthenticodeSignature` report `UnknownError`);
    [docs/spec/08-build-test-ci.md](../spec/08-build-test-ci.md#code-signing).
[^r3]: docs/spec/04-security.md "Supply chain and updates" (a SHA-256
    published with the release); docs/user/en/install.md step 2.
[^r4]: installer/README.md "Symbol archive"; symbols.md (ADR 0063; CI
    artifact `symbols`).
[^r5]: e2e.md "In CI on x64 and ARM64".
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
[^r16]: [docs/plan/phase4/memory.md](../plan/phase4/memory.md) (the
    headless test with `ANDRUNA_MEMORY_HOLD_SECS`, sampled from outside;
    the app shows no window, so graphics memory is not in it);
    docs/user/en/requirements.md.
