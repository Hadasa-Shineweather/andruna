# 0075 - The framework's calls into mainline modules that are not built

**Status:** accepted by the maintainer, 2026-12-01 (proposed 2026-11-29)

## Context
On Android every mainline module's framework jar (framework-bluetooth,
framework-nfc, framework-statsd, framework-sdksandbox, ...) is on the boot
class path. The framework build (ADR 0023) compiles frameworks/base against
some of them as compile-only API stubs (`jar = "stub"` in
aosp/framework/sources.toml) and does not fetch others at all; at run time
their classes do not exist. Two places call into every module
unconditionally when an app process starts:

- SystemServiceRegistry's static initializer calls about 35 module
  initializers (`<Module>FrameworkInitializer.registerServiceWrappers()`,
  `.initialize()`). With one class missing, the registry's static
  initializer fails and every `Context.getSystemService` call of the app
  fails with it.
- `ActivityThread.initializeMainlineModules()` (from `ActivityThread.main`)
  hands each module its service manager (`set<Name>ServiceManager`).

`ActivityThread.performLaunchActivity` also asks the SDK sandbox module
whether the intent starts a sandbox activity. The repair step of the
framework build turns the bodies of methods that do not compile into
"not built" exceptions, so `ActivityThread.main` and every activity launch
ended there.

## Decision
- The framework build (`aosp/framework/absent.py`, run by build.py before
  javac) changes the framework's calls into modules that are not built, in
  copies of the sources (`out/framework/absent`), keeping line numbers:
  - **Service registration** statements, a static call of a method named
    `registerServiceWrapper(s)`, `initialize` or `set...` on a class named
    `...Initializer...` whose class is not built (compile-only stub or not
    fetched), are left out. The module's services are not registered, so
    `getSystemService` answers null for them: Android's answer for a
    service the device does not have.
  - **Service registrations** (SystemServiceRegistry's `registerService(...)`
    statements, a module initializer's
    `SystemServiceRegistry.register...Service(...)`) whose fetcher names a
    type that is
    not built (not a framework source, not on the boot class path) are
    left out the same way: that one service is not registered. Without
    this, the repair step replaces the whole registration method, and
    with it every system service, for one missing manager class.
  - **Queries** listed in `absent.QUERIES` are replaced by the answer that is
    true without the module, with the reason next to it. The first entry:
    `SdkSandboxActivityAuthority.isSdkSandboxActivityIntent` is `false`
    (without the SDK sandbox no intent starts a sandbox activity).
- "Not built" is decided by the build's origin table, so a module whose jar
  is added later (as framework-connectivity-t was) is registered again
  without a change here.
- Every change is listed in `report.json` (`absent_modules`) next to the
  repair step's `not_built`.
- Three more parts the launch path needs come with this: telecom's
  dependency sources (`telecom_mainline_deps_srcs`, a filegroup whose
  sources come from a Soong config default; Andruna sets no Soong config
  variable, so the platform variant) and the
  framework's static libraries that are unstable AIDL interfaces of the
  fetched projects (`dropboxmanager_aidl-java`, the dynamic instrumentation
  and process info interfaces) are compiled into framework.jar, and
  `com.android.internal.pm.RoSystemFeatures` is generated as
  SystemFeaturesGenerator writes it for a product that declares no
  build-time features (every query goes to the package manager).
- Two jars that Android keeps beside framework.jar on the boot class path
  and whose classes the framework itself calls on an app's start path,
  framework-configinfrastructure (DeviceConfig) and
  framework-network-security-config (NetworkSecurityPolicy), are compiled
  into framework.jar when referenced (the build's implicit sources): a
  class that is not on the boot class path ends the app with
  NoClassDefFoundError, which no honest answer can replace. The classes
  and their behavior are AOSP's; only the jar they ship in differs.
- The framework build's annotation processors whose output the path
  needs are reproduced by the build script with the processors' output
  format: SystemFeaturesMetadata (SystemFeaturesMetadataProcessor) and
  `<Class>Cache` for classes annotated `@CachedPropertyDefaults`
  (CachedPropertyProcessor; UserManagerCache, without which UserManager
  has no constructor). Static libraries the framework links whose AIDL
  was not fetched are compiled in: apex_aidl_interface (ApexInfo,
  PackageParser.generatePackageInfo), vold's AIDL (IStorageManager), and
  modules-utils' parcelables as an AIDL import root (telecom's
  ITelecomService).

## Consequences
- Apps start without the modules: their managers are null, which apps
  handle as on devices without the feature; nothing reports a module's
  operation as done.
- A module query that is not listed still ends in the class not being found;
  it is listed when an app reaches it, with its honest answer.
- When a module's jar is built, its registrations come back by themselves.
