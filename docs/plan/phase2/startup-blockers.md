# Phase 2: startup blockers found by the framework audit

**Status:** 2026-12-01, first version: the tool and its validation on an
older build. The list for the current build of p2-headless-activity
follows in the next revision of this file.

## The tool

`python aosp/tools/framework_audit.py` reads the built boot class path (the
ART jars and the framework jars, as dex) and the built guest libraries (the
ART root's `lib64`, the hwui stage's `hwui/out`) and lists what can stop an
app process between `ActivityThread.main` and its first traversal:

- **native**: a `native` method on the path that no built library
  registers. Registrations are read from the libraries themselves: every
  JNINativeMethod array (`{name, signature, fnPtr}` triples in relocated
  data, Android's packed and RELR relocations decoded) and the `Java_...`
  exports. A class's method counts as registered when an array that holds
  it also holds the class's other natives.
- **not_built**: a method on the path whose body the framework build's
  repair step replaced (its `Andruna: not built: <reason>` exception,
  found in the dex).
- **class**: a class or method referenced on the path that is not on the
  boot class path, and classes the native libraries look up that are not
  built.
- **service**: a system service the path looks up by name
  (`ServiceManager.get*`, `getSystemService` through
  SystemServiceRegistry's fetchers) that neither the system server
  (`java/services`) nor andruna_inputd registers.

Reachability is a rapid type analysis over the dex code: static and direct
calls go to their target, virtual and interface calls to the overrides in
the classes instantiated so far, a class reference runs its `<clinit>`. The
walk starts with the classes the native libraries look up at registration
(`FindClass`, `GetMethodID`: they initialize the class), then the phases
main, bind, launch, resume and draw. Findings are ordered by phase, static
initializers first, then by the order the walk met them, each with the
shortest call chain (`--json`). The analysis does not evaluate conditions,
so a finding is a candidate; its chain says which condition guards it.

```
python aosp/tools/framework_audit.py --md out/startup-blockers.md --json out/startup-blockers.json
```

Defaults: `out/guest/x64/art-root` (javalib, framework, lib64) and
`out/guest/x64/hwui/out`, as `cargo xtask fetch-guest --stage framework
--stage hwui` leaves them. `--jar` and `--lib-dir` choose other builds.

## Validation on an older build

Run 46269407374 (framework, framework-java and hwui stages before the
GraphicsEnvironment, SurfaceControl.Transaction and OverlayProperties
fixes), with the current ART jars. The tool flags each blocker the runs met
since, in the order the runs met them:

| Rank | Finding | Fixed by |
| ---: | --- | --- |
| 2 | `SurfaceControl.nativeGetNativeTransactionFinalizer` from `SurfaceControl$Transaction.<clinit>`, at registration (libhwui looks the class up) | 48c1b4d |
| 3 | `SystemServiceRegistry.registerServices` not built (TelecomDependencies) | 11df657, 02f5c44 |
| 4 | `OverlayProperties.nGetDestructor` from its `<clinit>` | 1e41cfd |
| 5 | `PackageManager.maybeGetSdkFeatureIndex` not built (SystemFeaturesMetadata) | 8928882 |
| 9 | `UnboundedSdkLevel.setOf` not built (SdkLevel lost its methods) | 064e79a |
| 20 | `GraphicsEnvironment.isDebuggable` and the other GraphicsEnvironment natives | bb84b4a, e24e64b |

The same run lists 356 candidates (304 natives, 26 not built, 11 classes,
15 services).
