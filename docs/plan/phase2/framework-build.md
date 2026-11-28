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
ResourceTimer, Configuration, android.os.Binder, Parcel, ServiceManager,
ServiceManagerNative (on the binder stage's libbinder; hwbinder is two
functions that report no hwbinder thread, `aosp/guest/hwbinder_minimal.cpp`),
com.android.internal.os.RuntimeInit, ZygoteInit.nativeZygoteInit. Every
other class with natives (graphics, views, Process, database, media,
camera, ...) throws UnsatisfiedLinkError when a native is called.

android.os.Looper calls Binder.clearCallingIdentity, so a process that runs
the framework needs `/dev/binder`: sysd's broker in production, a broker
the test starts in `crates/andruna-app/tests/run.rs`.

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
  native, RuntimeInit.commonInit.

## Numbers

Development machine (Core Ultra 7 258V, 8 threads, 32 GB; several other
builds running at the same time, memory at times below 3 GB free), x64,
2026-11-28.

| | |
| --- | --- |
| framework.jar | 27,963 classes, 14.3 MB (dex) |
| framework-location.jar, framework-telecom.jar | 444 classes, 178 KB; 371 classes, 182 KB |
| framework-res.apk | 37.5 MB |
| Sources compiled | 6,172 Java and 2,368 AIDL files of the universe, plus generated sources: 28,778 classes before the split into jars |
| AIDL | 2,368 framework files and the HAL/service AIDL of sources.toml, all compiled (0 skipped) |
| javac | 6 rounds (5 repair rounds), 336 s in all; whole Java build without framework-res and AIDL generation 468 s |
| Left out (`repair.py`, report.json "not_built") | 2,762 changes: 2,222 in the three jars (195 classes of framework.jar; 1,376 methods, constructors or types), 540 in compile-only stubs |
| aconfig | every flag disabled; 37 flag packages of projects not fetched, from their uses |
| libandroid_runtime.so, libandroidfw.so, andruna_app_process | 3.9 MB, 10.8 MB, 44 KB (with DWARF) |
| aidl.exe (host) | 4.8 MB |
| FrameworkBasics run (start, the checks, exit) | about 0.9 s per run, interpreter or JIT (two test runs in 1.7 to 1.9 s with the Binder broker) |

The boot image still covers only the ART module's jars (with Bouncy Castle
and Conscrypt); the framework's jars run interpreted or JIT-compiled. A
boot image with framework.jar (dex2oat time, image size) is the next
measurement.

## Verification

`cargo test -p andruna-app --release --test run framework` with
`ANDRUNA_REQUIRE_FRAMEWORK=1`: `framework_basics_in_the_interpreter` and
`framework_basics_with_the_jit_and_the_boot_image` pass (3 runs of 3).
Each runs `tests/framework/src/FrameworkBasics.java` under
`andruna-app --framework`: SystemClock.uptimeMillis and elapsedRealtime,
SystemProperties.get/getInt (`ro.build.version.sdk` = 37) and a missing
property's default, Log.println and Log.isLoggable (the line reaches the
logd stand-in on stderr), Looper.prepare, Handler.sendMessage and
postDelayed (delivered after 52 to 71 ms for 50 ms), and from
Resources.getSystem() (framework-res.apk): android.R.string.ok ("OK"),
cancel ("Cancel"), com.android.internal.R.integer.config_shortAnimTime
(200), the Configuration and DisplayMetrics. The rest of andruna-app's
tests pass (11 of 11 integration tests).

Not verified: arm64 (the framework jars are architecture independent; the
natives were not built for arm64), the CI workflow's first run, a boot
image with the framework.

## Next steps toward system_server

1. Run Java Binder between two andruna-app processes
   (aosp/guest/binder/java/BinderEchoTest.java) with sysd's broker and
   servicemanager.
2. Build the module jars the framework needs at run time
   (framework-connectivity, framework-statsd, framework-configinfrastructure)
   so RuntimeInit runs and andruna_app_process becomes app_process.
3. A boot image that includes framework.jar (dex2oat with the framework
   jars), for start-up time.
4. services.jar: the same build over frameworks/base/services, with the
   repair list reviewed per service.
5. Replace the SDK's aapt2 and d8 with tools built from source.
