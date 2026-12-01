# First public preview: release checklist

What must be true before Andruna 0.1.0 is published as the first public
preview (roadmap phase 4). Each row has its status on main as of
2026-11-29 (main at `6dc56d1`) and a footnote with the evidence. The
maintainer closes each phase and decides the release.

Status words: **Done** (evidence on main), **Partial** (some of the
criterion has evidence, the rest is named), **Not done**, **Decision**
(the maintainer decides).

## Summary

The preview can honestly ship as "install and manage Android apps, apps do
not open yet" only if the maintainer accepts that phases 2 and 3 are not
closed. Phase 4's own product items are done or have their Windows side
done; their app side waits for the framework in app processes. The roadmap
lists phases 2 and 3 as prerequisites of a preview in which apps run.

## Phase 2: headless framework and system server

| # | Exit criterion | Status | Evidence |
| --- | --- | --- | --- |
| 2.1 | sysd with servicemanager and Binder over shared memory | Done (x64 and ARM64) | [^p2-1] |
| 2.2 | A test APK is installed (parsed, verified, dex2oat) | Done (x64 and ARM64) | [^p2-2] |
| 2.3 | Its Activity reaches `onResume` headless | Not done on main (work in progress, not merged) | [^p2-3] |
| 2.4 | Binder round trip meets its target (under 20 us) | Done with the default (adaptive) spinning: p50 about 6 to 7 us. Spinning now stops when calls are sparse, and idle costs no CPU (ADR 0102). Not met without spinning: p50 about 21 us on a light load, 21 to 28 us on a loaded machine. Measured on a loaded x64 machine only | [^p2-4] |

## Phase 3: windows, graphics and input

| # | Exit criterion | Status | Evidence |
| --- | --- | --- | --- |
| 3.1 | HWUI draws through ANGLE into a DirectComposition window | Partial: HWUI draws a scene in an app process into a compositor window (test program); not yet from the framework's views | [^p3-1] |
| 3.2 | Freeform resize with configuration changes | Partial: a native GL program started by sysd gets resizes in its task window; not yet as Android `Configuration` changes in an activity | [^p3-2] |
| 3.3 | Mouse, touch, keyboard, IME (Hebrew) | Partial: Windows input translated to Android events and consumed by libinput in a guest process; Hebrew layout and IME composition reach the interim input services; not yet in an app's views | [^p3-3] |
| 3.4 | Several pure-Java open-source apps usable end to end | Not done: 14 of 14 pinned apps install and compile, 0 of 14 reach `onCreate` | [^p3-4] |

## Phase 4: desktop product preview

| # | Exit criterion | Status | Evidence |
| --- | --- | --- | --- |
| 4.1 | Installer | Done: per user, both architectures, runtime and system root included, signed, end to end in CI on x64 and ARM64 | [^p4-1] |
| 4.2 | `andruna-launch` | Done: starts sysd and the app, uninstall entry; reports a refused start in a Windows dialog | [^p4-2] |
| 4.3 | Start menu | Done: shortcut per launcher activity with icon and AppUserModelID; removed with the app and with Andruna | [^p4-3] |
| 4.4 | Manager app (library, app page, settings) | Done, plus Diagnostics; Clear data, window size and GPU preference say "not available yet" | [^p4-4] |
| 4.5 | Notifications | Partial: the manager's bridge to Windows notifications is done and tested; sysd has no notification service yet, so no app notification reaches it | [^p4-5] |
| 4.6 | Clipboard | Partial: sysd's side and the broker protocol done and tested with the real Windows clipboard; the Java `clipboard` service is not built | [^p4-6] |
| 4.7 | File pickers | Partial: grants, broker and the Windows file dialog done and tested end to end from sysd to the manager; the documents provider and picker activity in Java are not built | [^p4-7] |
| 4.8 | AppContainer isolation on | Done: every app process in its own AppContainer, no fallback; capabilities from granted permissions | [^p4-8] |
| 4.9 | Crash dialog and diagnostics | Done | [^p4-9] |
| 4.10 | Spikes S6 and S7 done | Done (written results) | [^p4-10] |
| 4.11 | First public preview | This checklist | |

## Release items

| # | Item | Status | Evidence |
| --- | --- | --- | --- |
| R1 | Installer built from main at the release commit, both architectures, signed and timestamped; signer and timestamp verified | Not done for the release commit (done for `167b7f4`) | [^r1] |
| R2 | Signing certificate Windows trusts (today a self-signed certificate: SmartScreen warns) | Decision | [^r2] |
| R3 | SHA-256 of the installer published with the release | Not done (the user docs ask users to compare it) | [^r3] |
| R4 | Symbol archives of the release build kept (not published in the installer) | Not done for the release commit | [^r4] |
| R5 | End-to-end test green on the release installer, x64 and ARM64 | Not done for the release commit (green on run 46259222311) | [^r5] |
| R6 | Isolation stated honestly to users (04-security.md) | Done: user docs, Permissions and isolation | [^r6] |
| R7 | User docs in English and Hebrew, matching the product | Done, without screenshots | [^r7] |
| R8 | Screenshots in the user docs (01-product.md asks for them) | Not done | [^r8] |
| R9 | Release notes | Draft: [RELEASE_NOTES-0.1.0-preview.md](RELEASE_NOTES-0.1.0-preview.md) | |
| R10 | Third-party notices complete for everything in the installer (ART, ANGLE, ICU, the system root, .NET, Windows App SDK) | To verify against the staged files | [^r10] |
| R11 | Version in `ui/Directory.Build.props` is 0.1.0 | Done | [^r11] |
| R12 | Product name check (trademarks, domains) | Decision (open question 13) | [^r12] |
| R13 | An issue tracker for problem reports (the user docs link to the repository's GitHub issues) | Decision: enable issues, or change the link | [^r13] |
| R14 | Outside contributions: the CLA is a draft | Decision before accepting contributions (not needed for the release itself) | [^r14] |
| R15 | Phase 1 closed by the maintainer (evidence on x64 and ARM64; Linux comparison of the lx suite open) | Decision | [^r15] |

## Open questions for the maintainer

1. Ship the preview before phase 2's `onResume` and phase 3's apps land,
   with apps that install but do not open? The user docs are written for
   that case; if not, they need only the status page and release notes
   changed.
2. Signing certificate for the public installer (R2).
3. System requirements: no minimum RAM is measured; the docs suggest 8 GB
   and at least 1 GB of free disk. Confirm or replace with measured values.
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
[^p2-3]: [docs/plan/phase3/app-sweep.md](../plan/phase3/app-sweep.md) "First
    results" ("The headless activity work ... is not on main yet"); e2e.md
    step 5 (the APK is refused: "framework.jar is not part of this
    runtime"); [docs/plan/phase2/app-lifecycle.md](../plan/phase2/app-lifecycle.md)
    "Not done". The framework itself runs in app processes:
    [docs/plan/phase2/framework-build.md](../plan/phase2/framework-build.md)
    "Verification" (FrameworkBasics, x64 and arm64 CI run 46241335589).
[^p2-4]: binder.md, libbinder and raw protocol tables (p50 6.7 to 9.9 us
    with spinning, 26.6 to 38.4 us without; "Heavily loaded", before ADR
    0102). Also "Wake-ups, CPU and the spin default (ADR 0102)": four
    wake-ups per round trip, CPU per call for back-to-back and sparse
    calls, idle CPU. Target in
    [docs/spec/05-performance.md](../spec/05-performance.md).
[^p3-1]: [docs/plan/phase3/hwui.md](../plan/phase3/hwui.md) "Part 3",
    "Verification" (`hwui_scene --window` in an app process; CI run
    46237004872 on x64 and arm64) and "What is not done" (JNI,
    Choreographer, cross-process buffers).
[^p3-2]: [docs/plan/phase3/compositor-in-sysd.md](../plan/phase3/compositor-in-sysd.md)
    "Tests" (`a_started_app_draws_into_its_task_window`, resize reaches the
    producer) and "Not done" (framework apps);
    [docs/plan/phase3/compositor.md](../plan/phase3/compositor.md);
    ADR 0031.
[^p3-3]: [docs/plan/phase3/input-framework.md](../plan/phase3/input-framework.md)
    "Verification" (`tests/input_framework.rs`, `input_services`: Hebrew
    layout, composition and commit) and "Not done in this round";
    compositor.md "Not done in this round" (TSF text store, touchpad pinch).
[^p3-4]: app-sweep.md "First results" (2026-11-29, x64; arm64 not run).
[^p4-1]: [installer/README.md](../../installer/README.md); e2e.md "Goals and
    status", "What works end to end" (38 steps, x64 signed) and "In CI on
    x64 and ARM64" (run 46259222311, unsigned).
[^p4-2]: crates/andruna-launch (`host_failed` in `res/strings.en.txt` and
    `res/strings.he.txt`); app-lifecycle.md "Tests" (`cargo test -p
    andruna-launch`); pkg.md "Uninstall entry"; e2e.md step 5.
[^p4-3]: pkg.md "Start menu shortcuts" (ADR 0034); e2e.md steps 3, 7 and 8.
[^p4-4]: [ui/README.md](../../ui/README.md) "Pages"; `dotnet test
    ui/tests/Andruna.Manager.Tests`; e2e.md step 6 (screenshots of library
    and app page against the installed sysd).
[^p4-5]: ui/README.md "Notifications" (ADR 0033); crates/andruna-sysd/src/events.rs
    ("the notification service once it exists").
[^p4-6]: [docs/plan/phase4/clipboard-and-files.md](../plan/phase4/clipboard-and-files.md)
    "Verification" (`--test clipboard`, `--test broker`) and "Not done"
    (ADR 0073).
[^p4-7]: clipboard-and-files.md "Verification" (`--test documents`,
    `RealSysdPickerTests`, `WindowsFileDialogTests`) and "Not done"
    (ADR 0074).
[^p4-8]: crates/andruna-sysd/src/appcontainer/mod.rs (module docs: "nothing
    falls back to running outside the container"; `capabilities_for`);
    app-lifecycle.md "What runs" (token SID checked); e2e.md step 5 on x64
    and ARM64; [docs/spec/04-security.md](../spec/04-security.md);
    ADR 0007, 0035, 0036. Brokered camera, microphone and location wait
    for phase 6.
[^p4-9]: ui/README.md "Crash dialog" and "Diagnostics" (ADR 0070);
    app-lifecycle.md (AppCrashed event); [docs/plan/phase4/symbols.md](../plan/phase4/symbols.md)
    (crash frames, `cargo xtask symbolize` reads a problem report).
[^p4-10]: [docs/plan/spike-results/S6.md](../plan/spike-results/S6.md)
    (ADR 0069, 0070); [docs/plan/spike-results/S7.md](../plan/spike-results/S7.md)
    (ADR 0035, 0036; arm64 not run in S7 itself, AppContainer start on
    ARM64 shown by e2e.md in CI).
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
    [docs/user/en/permissions-and-isolation.md](../user/en/permissions-and-isolation.md).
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
