# 0051 - The system server: a host process started by sysd

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-28)

## Context
The components spec puts the services whose logic is the framework's own
(`activity`, `activity_task`, `package`, `window`, ...) in Java, "in a Java
runtime inside sysd". sysd is a Windows process in Rust: the launcher pipe
server, the AppContainer launcher, the Binder broker. ART needs
andruna-linker and andruna-lx, which own process-wide state (the guest
address space, signal delivery through vectored exception handlers, the
fd and mount tables). Running ART inside sysd would put the broker, the
launcher and a guest runtime in one failure domain and give guest code
sysd's rights (it creates every AppContainer). An app process
(`ActivityThread.main`) also needs the system to know which activity to
launch when it attaches, and sysd is where StartPackage arrives.

## Decision
- The framework's Java services run in one guest process, the **system
  server**: `andruna-app --host` with the new `System` entry, package
  `android`, uid 1000 (AID_SYSTEM) as its Binder identity. sysd starts it
  through the supervisor before the first app with the framework entry,
  after servicemanager is the context manager; it is an AppContainer
  process like an app (own profile, `data\android` as its guest `/`), with
  one extra capability, `andrunaSystem`, which sysd grants read access to
  each launched package's code directory. It sees all installed code at
  `/data/app` (read-only, as on a device).
- It runs `andruna_app_process --application --runtime-init`
  (AndroidRuntime::start, ADR 0024: RuntimeInit.main first, with its
  uncaught exception handlers, then the Binder thread pool) with
  `/system/framework/andruna-services.jar` as its class path and
  `org.andruna.server.SystemServer` as main class, which registers the
  services with servicemanager under Android's names and prints
  `@andruna ready`.
- **Control channel:** its standard input is a pipe only sysd holds, with
  UTF-8 lines: `andruna-system 1`, `display <w> <h> <dpi> <hz>` (the
  primary monitor), `package <name> <uid> <permissions>`, and
  `launch <seq> <package> <uid> <activity|->` before sysd creates the app's
  process. Replies are standard output lines starting with `@andruna `
  (`ready`, `attached`, `resumed`, `failed`, `missing`); other output is
  logged as before. They are written to file descriptor 1 itself:
  RuntimeInit.main sends `System.out` to the log in an application
  process.
- **App processes** with the framework entry run `andruna_app_process
  --application --runtime-init` with `android.app.ActivityThread` and `seq=<n>`, get a
  private Binder channel (an inherited handle named in `Attach::binder`,
  host protocol 3, after ADR 0056's version 2) with the package's uid (from andruna-pkg's
  database, registered with the broker before the process runs), the
  property `servicemanager.ready`, and their code at `/data/app/<package>`.
  `attachApplication` is matched to the announced launch by its sequence
  number and calling uid; the system server binds the application and
  sends one ClientTransaction with LaunchActivityItem and
  ResumeActivityItem, as ActivityTaskSupervisor does. The app's
  `activityResumed` is reported to sysd (`@andruna resumed`). An activity
  that finishes (`finishActivity`) is sent a DestroyActivityItem, which
  takes it through onPause and onStop to onDestroy.
- **Headless** (phase 2) means an activity whose theme is Android's
  `Theme.NoDisplay`: no window is added when it resumes, and, as Android
  requires, it finishes before onResume completes. An activity with a
  window needs the compositor's surface and display events (phase 3).
- **Process identity.** Every framework process reports its Android uid
  to its own code: the host process sets lx's ids to the uid of its
  assignment (the package's uid; 1000 for the system server), so
  `getuid()` and `Process.myUid()` equal the Binder calling uid that sysd
  registered for the process. The AttributionSource an app sends (checked
  by content providers) is then correct. Files keep belonging to the
  process's ids, except that an app process (uid 10000 and above) is
  given the other permission bits under `/data/app` and `/system`, which
  the system owns on Android: an app can read its APK but not write it,
  and ART loads the APK as read-only code.
- Hardware and Windows-facing services stay in Rust in sysd (not part of
  this decision); the spec's "inside sysd" now reads "in the system server
  process sysd starts".

## Consequences
- A failure in the Java services ends the system server, not sysd; framework
  starts then fail with `HostStartFailed` until the next start brings it up
  again. Apps that were attached lose their binders, as on Android when
  system_server dies.
- One more process (one ART runtime with the framework); it shares the
  boot image view like apps.
- sysd answers StartPackage when the app's runtime runs, as for main-class
  programs; the resumed report is separate (tests wait for it).
- The control protocol is Andruna's; nothing of it is visible to apps.
- Only launched packages are announced to the system server so far; package
  queries about other installed packages answer "not installed" until sysd
  sends the whole database.
