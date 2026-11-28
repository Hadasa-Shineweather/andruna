# Phase 2: building the Android framework

Status of the framework build (frameworks/base at android-17.0.0_r1) and of
running Java code with it in an app process. Design decisions: [ADR
0023](../../decisions/0023-framework-java-build.md) (how framework.jar is
built), [ADR 0024](../../decisions/0024-framework-start-in-app-processes.md)
(how an app process starts the framework before system_server), [ADR
0026](../../decisions/0026-aidl-compiler-build-tool.md) (the AIDL compiler).

## Building

```
cargo xtask fetch && cargo xtask patch
python aosp/tools/build_host.py                       # out/host/<arch>/bin/aidl.exe
python spikes/s1/java/build_boot.py                   # boot class path jars
python aosp/tools/build_guest.py --arch x64           # sysroot, bionic, libc++, ...
python aosp/tools/build_guest.py --arch x64 art binder
python aosp/framework/build.py                        # out/framework: jars, framework-res.apk
python aosp/tools/build_guest.py --arch x64 framework # natives, staged into the ART root
cargo build -p andruna-app --release
python tests/framework/build.py                       # out/framework-tests/frameworkbasics.dex
andruna-app --art-root out\guest\x64\art-root --framework ^
    --classpath out\framework-tests\frameworkbasics.dex FrameworkBasics
```

CI: `.github/workflows/framework.yml` runs all of it on x64 and the
framework tests of andruna-app with `ANDRUNA_REQUIRE_FRAMEWORK=1`.

## Host tools

| Tool | How | Notes |
| --- | --- | --- |
| aidl | built from system/tools/aidl as a Windows program with llvm-mingw (`aosp/host`, `build_host.py`), with the Windows variants of libbase, liblog, fmtlib and gtest | bison and flex from `ANDRUNA_BISON`/`ANDRUNA_FLEX`, PATH or MSYS2, else a checksummed win_flex_bison download; shared with the binder stage |
| aapt2, d8 | the Android SDK build-tools 37 binaries build_boot.py downloads (build-time only) | to be replaced by builds from frameworks/base/tools/aapt2 and R8 |
| protoc-gen-javastream | `gen_javastream.py`: parses the .proto files and writes the same Java | no protoc needed |
| stats-log-api-gen (Java) | `gen_statslog.py` | without per-field annotations (ADR 0023) |
| sysprop_java | `gen_sysprop.py` | same output as JavaGen.cpp |
| javanano | `gen_nano.py` | messages, enums, repeated and packed fields; no maps, groups, extensions |
| aconfig (Java) | `gen_aconfig.py` | every flag disabled |
| logtags | `gen_logtags.py` | |

## What is built

| Output | From | Notes |
| --- | --- | --- |
| framework.jar | `framework-non-updatable-sources` (6172 Java and 2368 AIDL files of frameworks/base and frameworks/native), its generated sources and static libraries | see "Not built" |
| framework-location.jar, framework-telecom.jar | location/java, telecomm/framework/java | their own jars on the boot class path, as on Android |
| framework-res.apk | core/res with aapt2 (`--private-symbols com.android.internal`, `-x`, sparse encoding), the remote color resources | R.java and Manifest.java for framework.jar |
| libandroidfw.so | libs/androidfw | without the PNG, backup and CursorWindow sources |
| libandroid_runtime.so | AndroidRuntime.cpp and the JNI sources listed in `aosp/modules/framework_natives.cmake` | links the binder stage's libutils, libcutils and libbinder |
| andruna_app_process | `aosp/guest/andruna_app_process.cpp` | AndroidRuntime::start for one main class (ADR 0024) |

## Natives registered

android.os.SystemClock, SystemProperties, MessageQueue, Trace (on atrace,
which reports tracing off), android.util.Log, EventLog, CharsetUtils,
android.content.res.AssetManager, ApkAssets, StringBlock, XmlBlock,
ResourceTimer, Configuration, com.android.internal.os.RuntimeInit,
ZygoteInit.nativeZygoteInit. Every other class with natives (graphics,
views, Binder and Parcel, Process, database, media, camera, ...) throws
UnsatisfiedLinkError when a native is called.

## Not built (stubs and left-out parts)

- Module APIs (DeviceConfig, Connectivity, Bluetooth, Wi-Fi, Permission,
  AppSearch, IKE, HealthFitness, MediaProvider, Media, StatsD) are
  compile-only stubs from their sources; their classes are not on the boot
  class path, so code that uses them fails with NoClassDefFoundError.
- `repair.py` lists in `out/framework/report.json` ("not_built") every
  method, field initializer, member or type it left out because a
  dependency is missing; such methods throw
  `UnsupportedOperationException("Andruna: not built: ...")`.
- HIDL interfaces, the perfetto SDK natives, HWUI and every graphics
  native, libbinder's Java JNI (libbinder exists; the JNI is the next
  step), RuntimeInit.commonInit.

## Numbers

Measured on the development machine (Core Ultra 7 258V, 8 threads, other
builds running in parallel): see the tables below.

| | |
| --- | --- |
| framework.jar | (filled in by the measurement run) |

## Next steps toward system_server

1. Link libandroid_runtime's Binder JNI (android_util_Binder, Parcel,
   ServiceManager) against the binder stage's libbinder, with a minimal
   libhwbinder (selfOrNull, getServingStackPointer), and run Java Binder
   between two andruna-app processes.
2. Build the module jars the framework needs at run time
   (framework-connectivity, framework-statsd, framework-configinfrastructure)
   so RuntimeInit runs and andruna_app_process becomes app_process.
3. A boot image that includes framework.jar (dex2oat with the framework
   jars), for start-up time.
4. services.jar: the same build over frameworks/base/services, with the
   repair list reviewed per service.
5. Replace the SDK's aapt2 and d8 with tools built from source.
