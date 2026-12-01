# 0024 - Starting the framework in an app process before system_server

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-28)

## Context
On Android an app process starts from zygote: app_process runs
AndroidRuntime::start, which creates the VM, registers the framework's JNI
natives (startReg) and calls com.android.internal.os.RuntimeInit, whose
commonInit() touches TrafficStats (framework-connectivity-t) and MimeMap,
and whose nativeFinishInit starts the Binder thread pool. Andruna builds
only part of the framework's natives so far and none of the module jars
RuntimeInit needs.

## Decision (proposed)
- `andruna-app --framework` runs `andruna_app_process` (aosp/guest), a
  small Andruna program with app_process's start outside the zygote:
  AndroidRuntime::start("com.android.internal.os.RuntimeInit") with
  `--runtime-init`, whose main runs preForkInit (MimeMap) and commonInit
  (the default uncaught exception handlers, the time zone supplier,
  java.util.logging's handler, http.agent, TrafficStats' socket tagger),
  then nativeFinishInit calls back into the program, which starts the
  Binder thread pool (`--application`) and runs <main class>.main, as
  AppRuntime::onStarted does. main() receives the class name as its first
  argument, as every class started by AndroidRuntime::start does.
- framework-connectivity-t.jar (packages/modules/Connectivity
  framework-t, TrafficStats and the network statistics API) is built from
  its sources as its own boot class path jar, because commonInit uses
  TrafficStats; the other module APIs stay compile-only.
- android.os.Process's natives are registered. The guest has no cgroups:
  libprocessgroup's API is an Andruna stand-in where every cgroup and task
  profile operation fails with ENOSYS (setThreadGroup, setProcessGroup and
  getProcessGroup throw, as on a kernel without cgroups); priorities,
  uids, setArgV0 and the /proc readers are the real code. Memory figures
  come from libmeminfo's ProcMemInfo and an Andruna SysMemInfo reader of
  /proc/meminfo; where the guest has no such file the call reports
  failure (getFreeMemory throws its "SysMemInfo read failed" exception).
- mimemap's resources include Debian's mime.types from
  external/mime-support, a table of MIME types that AOSP records as
  public domain ("legacy_unencumbered"); it is data, not code, and is
  accepted under ADR 0006's public domain rule, listed in
  THIRD_PARTY_NOTICES.
- The boot class path is the ART module's jars, then framework.jar,
  framework-location.jar, framework-telecom.jar in /system/framework (the
  ART root's `framework` directory, mounted by andruna-app). The primary
  boot image stays the ART module's jars; `andruna-app --framework
  --compile-boot` compiles the framework's jars into a boot image
  extension on top of it (`/system/framework/<isa>/boot-framework.art`,
  one image per jar, compiler filter `speed`, no boot profile yet), and a
  run with the framework loads it after the primary image when it exists.
  Without it the framework's jars run interpreted or JIT-compiled.
- libandroid_runtime registers the natives that are built (a gated patch
  of AndroidRuntime.cpp, `patches/frameworks/base/0001`); a class whose
  natives are not registered throws UnsatisfiedLinkError when one is
  called. android.os.Trace uses cutils' atrace (`tracing_atrace.cpp`), which
  reports tracing as off; the perfetto SDK is not built.
- android.os.Build.VERSION reads two properties ADR 0019's defaults do
  not set; andruna-lx adds them with the values of this build:
  `ro.build.version.sdk_full` = `37.0` (SDK 37, minor 0, release 17.0) and
  `ro.build.version.all_codenames` = `REL` (a release build). Applications
  see both (Build.VERSION.SDK_INT_FULL, ACTIVE_CODENAMES).
- The framework's Looper uses Binder (calling identity), so the process
  needs `/dev/binder`, from sysd's broker.
- The zygote (ZygoteInit, fork and specialize) replaces this start once
  system_server exists.

## Consequences
- Java programs and tests use Looper, Handler, SystemClock, Log,
  SystemProperties and the system Resources now, with the framework's own
  code and natives.
- Every framework process has RuntimeInit's state (uncaught exception
  handlers, http.agent, MimeMap, socket tagger) before its main runs; an
  uncaught exception is reported to ActivityManager once system_server
  exists, and only logged before.
- Applications that move threads between cgroups get the errors a kernel
  without cgroups gives.
