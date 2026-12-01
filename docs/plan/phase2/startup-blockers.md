# Phase 2: startup blockers found by the framework audit

**Status:** 2026-12-01. The list below is the audit of p2-headless-activity's
current outputs: framework-java of run 46554451041 (3287fa2), framework and
hwui of run 46541865171 (1e41cfd), the ART jars of run 46617745900. 383
candidates: 295 natives in 50 classes, 33 methods not built, 11 classes, 44
services.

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

## Reading the list

The walk over-approximates virtual calls (any instantiated subclass), so
some chains are not taken on Andruna: a `HashMap.put` that reaches
`KeyCharacterMap.equals`, a Parcelable read the path never receives. Each
chain says which. The candidates the runs are most likely to meet next,
from their chains:

- `ClassLoaderFactory.createClassloaderNamespace` (rank 22): every
  `LoadedApk.makeApplicationInner` creates the app's class loader through
  it (the classloader namespace JNI of libandroid_runtime,
  com_android_internal_os_ClassLoaderFactory.cpp, on libnativeloader).
- `PerfettoTrace$Category.native_is_enabled` and `PerfettoTrackEventExtra`
  (ranks 5, 24, 25): `MessageQueue.enqueueMessage` traces message counts
  when its flag is on.
- `DisplayEventReceiver` (rank 7) when Choreographer is first created
  (ViewRootImpl, and any app that animates), `SurfaceControl`,
  `Surface`, `InputChannel`, `InputEventReceiver`, `BLASTBufferQueue` at
  the decor view (resume).
- `UserManager.isUserUnlocked` (rank 21, not built) on
  `ActivityThread.acquireProvider`'s failure path, `StorageManager`,
  `MediaSessionManager` and `AudioManager` not built for apps that use them.
- SystemServiceRegistry's connectivity and telecom initializers (ranks 3
  and 4) are not built and throw inside the registry's static
  initializer.

## The list

Generated by `framework_audit.py --md` (`--top 40`).

### register: native registration: classes the runtime's libraries look up

1. **native** `android.view.SurfaceControl.nativeGetNativeSurfaceControlFinalizer()J` (static initializer): no registration in the built libraries.
   Path: `android.view.SurfaceControl$Transaction.<clinit>()V` > `android.view.SurfaceControl.<clinit>()V` > `android.view.SurfaceControl.nativeGetNativeSurfaceControlFinalizer()J`
   Fix: register its natives: build `android_view_SurfaceControl.cpp` (or the JNI file that registers `android.view.SurfaceControl`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
2. **native** `android.view.SurfaceControl.nativeGetNativeTransactionFinalizer()J` (static initializer): no registration in the built libraries.
   Path: `android.view.SurfaceControl$Transaction.<clinit>()V` > `android.view.SurfaceControl.-$$Nest$smnativeGetNativeTransactionFinalizer()J` > `android.view.SurfaceControl.nativeGetNativeTransactionFinalizer()J`
   Fix: register its natives: build `android_view_SurfaceControl.cpp` (or the JNI file that registers `android.view.SurfaceControl`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.

### main: ActivityThread.main, attach, the main looper prepared

3. **not_built** `android.net.ConnectivityFrameworkInitializerTiramisu.registerServiceWrappers()V` (static initializer): cannot find symbol (method isAtLeastV(), class SdkLevel).
   Path: `android.app.ActivityThread.main([Ljava/lang/String;)V` > `android.app.ActivityThread.attach(ZJ)V` > ... > `android.app.ContextImpl.<init>(Landroid/app/ContextImpl;Landroid/app/ActivityThread;Landroid/app/LoadedApk;Landroid/content/ContextParams;Ljava/lang/String;Landroid/content/AttributionSource;Ljava/lang/String;Landroid/os/IBinder;Landroid/os/UserHandle;ILjava/lang/ClassLoader;Ljava/lang/String;IZ)V` > `android.app.SystemServiceRegistry.<clinit>()V` > `android.app.SystemServiceRegistry.registerServices()V` > `android.net.ConnectivityFrameworkInitializerTiramisu.registerServiceWrappers()V`
   Fix: fix the compile error the repair step worked around (report.json lists it).
4. **not_built** `android.telecom.TelecomFrameworkInitializer.registerServiceWrapper()V` (static initializer): constructor TelecomManager in class TelecomManager cannot be applied to given types;.
   Path: `android.app.ActivityThread.main([Ljava/lang/String;)V` > `android.app.ActivityThread.attach(ZJ)V` > ... > `android.app.SystemServiceRegistry.registerServices()V` > `com.android.internal.telecom.TelecomDependencies.registerServiceWrapper()V` > `com.android.internal.telecom.DependencyAdapter.registerServiceWrapper()V` > `android.telecom.TelecomFrameworkInitializer.registerServiceWrapper()V`
   Fix: fix the compile error the repair step worked around (report.json lists it).
5. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_init()J` (static initializer): no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.<clinit>()V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.<init>(ZLcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.<init>(Lcom/android/internal/dev/perfetto/sdk/PerfettoNativeMemoryCleaner;)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_init()J`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
6. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_delete()J` (static initializer): no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.<clinit>()V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.<init>(ZLcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.<init>(Lcom/android/internal/dev/perfetto/sdk/PerfettoNativeMemoryCleaner;)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_delete()J`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
7. **native** `android.view.DisplayEventReceiver.nativeGetDisplayEventReceiverFinalizer()J` (static initializer): no registration in the built libraries.
   Path: `java.io.Console.<clinit>()V` > `java.nio.charset.Charset.forName(Ljava/lang/String;)Ljava/nio/charset/Charset;` > ... > `android.view.Choreographer.<init>(Landroid/os/Looper;)V` > `android.view.Choreographer.<init>(Landroid/os/Looper;J)V` > `android.view.DisplayEventReceiver.<clinit>()V` > `android.view.DisplayEventReceiver.nativeGetDisplayEventReceiverFinalizer()J`
   Fix: register its natives: build `android_view_DisplayEventReceiver.cpp` (or the JNI file that registers `android.view.DisplayEventReceiver`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
8. **not_built** `com.android.modules.utils.build.UnboundedSdkLevel.setOf([Ljava/lang/String;)Ljava/util/Set;` (static initializer): cannot find symbol (method isAtLeastR(), class SdkLevel).
   Path: `android.app.ActivityThread.main([Ljava/lang/String;)V` > `android.app.ActivityThread.attach(ZJ)V` > ... > `android.content.pm.parsing.ApkLiteParseUtils.parseApkLite(Landroid/content/pm/parsing/result/ParseInput;Ljava/lang/String;Landroid/content/res/XmlResourceParser;Landroid/content/pm/SigningDetails;I)Landroid/content/pm/parsing/result/ParseResult;` > `android.content.pm.parsing.FrameworkParsingPackageUtils.computeTargetSdkVersion(ILjava/lang/String;[Ljava/lang/String;Landroid/content/pm/parsing/result/ParseInput;Z)Landroid/content/pm/parsing/result/ParseResult;` > `com.android.modules.utils.build.UnboundedSdkLevel.<clinit>()V` > `com.android.modules.utils.build.UnboundedSdkLevel.setOf([Ljava/lang/String;)Ljava/util/Set;`
   Fix: fix the compile error the repair step worked around (report.json lists it).
9. **native** `android.media.AudioSystem.native_getMaxChannelCount()I` (static initializer): no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.media.AudioRecordingConfiguration.<init>(Landroid/os/Parcel;)V` > `android.media.AudioFormat.<clinit>()V` > `android.media.AudioSystem.<clinit>()V` > `android.media.AudioSystem.native_getMaxChannelCount()I`
   Fix: register its natives: build `android_media_AudioSystem.cpp` (or the JNI file that registers `android.media.AudioSystem`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
10. **native** `android.media.AudioSystem.native_getMaxSampleRate()I` (static initializer): no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.media.AudioRecordingConfiguration.<init>(Landroid/os/Parcel;)V` > `android.media.AudioFormat.<clinit>()V` > `android.media.AudioSystem.<clinit>()V` > `android.media.AudioSystem.native_getMaxSampleRate()I`
   Fix: register its natives: build `android_media_AudioSystem.cpp` (or the JNI file that registers `android.media.AudioSystem`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
11. **native** `android.media.AudioSystem.native_getMinSampleRate()I` (static initializer): no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.media.AudioRecordingConfiguration.<init>(Landroid/os/Parcel;)V` > `android.media.AudioFormat.<clinit>()V` > `android.media.AudioSystem.<clinit>()V` > `android.media.AudioSystem.native_getMinSampleRate()I`
   Fix: register its natives: build `android_media_AudioSystem.cpp` (or the JNI file that registers `android.media.AudioSystem`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
12. **native** `android.util.jar.StrictJarFile.nativeNextEntry(J)Ljava/util/zip/ZipEntry;` (static initializer): no registration in the built libraries.
   Path: `java.util.prefs.Preferences.<clinit>()V` > `java.util.prefs.Preferences.factory()Ljava/util/prefs/PreferencesFactory;` > `android.util.jar.StrictJarFile$EntryIterator.hasNext()Z` > `android.util.jar.StrictJarFile.-$$Nest$smnativeNextEntry(J)Ljava/util/zip/ZipEntry;` > `android.util.jar.StrictJarFile.nativeNextEntry(J)Ljava/util/zip/ZipEntry;`
   Fix: register its natives: build `android_util_jar_StrictJarFile.cpp` (or the JNI file that registers `android.util.jar.StrictJarFile`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
13. **native** `android.view.KeyCharacterMap.nativeEquals(JJ)Z` (static initializer): no registration in the built libraries.
   Path: `dalvik.system.VMDebug.<clinit>()V` > `java.util.HashMap.put(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;` > `java.util.HashMap.putVal(ILjava/lang/Object;Ljava/lang/Object;ZZ)Ljava/lang/Object;` > `android.view.KeyCharacterMap.equals(Ljava/lang/Object;)Z` > `android.view.KeyCharacterMap.nativeEquals(JJ)Z`
   Fix: register its natives: build `android_view_KeyCharacterMap.cpp` (or the JNI file that registers `android.view.KeyCharacterMap`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
14. **native** `android.window.ScreenCaptureInternal.getNativeListenerFinalizer()J` (static initializer): no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.view.accessibility.IAccessibilityInteractionConnection$Stub.onTransact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.window.ScreenCaptureInternal$ScreenCaptureListener.<clinit>()V` > `android.window.ScreenCaptureInternal.-$$Nest$smgetNativeListenerFinalizer()J` > `android.window.ScreenCaptureInternal.getNativeListenerFinalizer()J`
   Fix: register its natives: build `android_window_ScreenCaptureInternal.cpp` (or the JNI file that registers `android.window.ScreenCaptureInternal`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
15. **native** `android.hardware.SyncFence.nGetDestructor()J` (static initializer): no registration in the built libraries.
   Path: `java.lang.System.<clinit>()V` > `java.lang.System.initUnchangeableSystemProperties()Ljava/util/Properties;` > ... > `android.view.ViewRootImpl$5.accept(Landroid/view/SurfaceControl$TransactionStats;)V` > `android.view.SurfaceControl$TransactionStats.getPresentFence()Landroid/hardware/SyncFence;` > `android.hardware.SyncFence.<clinit>()V` > `android.hardware.SyncFence.nGetDestructor()J`
   Fix: register its natives: build `android_hardware_SyncFence.cpp` (or the JNI file that registers `android.hardware.SyncFence`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
16. **native** `android.view.SurfaceControl.nativeGetJankDataListenerWrapperFinalizer()J` (static initializer): no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.view.SurfaceControl.addOnJankDataListener(Landroid/view/SurfaceControl$OnJankDataListener;)Landroid/view/SurfaceControl$OnJankDataListenerRegistration;` > `android.view.SurfaceControl$OnJankDataListenerRegistration.<clinit>()V` > `android.view.SurfaceControl.-$$Nest$smnativeGetJankDataListenerWrapperFinalizer()J` > `android.view.SurfaceControl.nativeGetJankDataListenerWrapperFinalizer()J`
   Fix: register its natives: build `android_view_SurfaceControl.cpp` (or the JNI file that registers `android.view.SurfaceControl`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
17. **native** `android.window.InputTransferToken.nativeGetNativeInputTransferTokenFinalizer()J` (static initializer): no registration in the built libraries.
   Path: `android.graphics.Typeface.<clinit>()V` > `android.graphics.Typeface.staticInitializer()V` > ... > `android.view.SurfaceControlViewHost$SurfacePackage.writeToParcel(Landroid/os/Parcel;I)V` > `android.window.InputTransferToken.writeToParcel(Landroid/os/Parcel;I)V` > `android.window.InputTransferToken.<clinit>()V` > `android.window.InputTransferToken.nativeGetNativeInputTransferTokenFinalizer()J`
   Fix: register its natives: build `android_window_InputTransferToken.cpp` (or the JNI file that registers `android.window.InputTransferToken`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
18. **native** `android.window.InputTransferToken.nativeGetBinderTokenRef(J)J` (static initializer): no registration in the built libraries.
   Path: `dalvik.system.VMDebug.<clinit>()V` > `java.util.HashMap.put(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;` > `java.util.HashMap.hash(Ljava/lang/Object;)I` > `android.window.InputTransferToken.hashCode()I` > `android.window.InputTransferToken.nativeGetBinderTokenRef(J)J`
   Fix: register its natives: build `android_window_InputTransferToken.cpp` (or the JNI file that registers `android.window.InputTransferToken`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
19. **native** `android.window.InputTransferToken.nativeEquals(JJ)Z` (static initializer): no registration in the built libraries.
   Path: `dalvik.system.VMDebug.<clinit>()V` > `java.util.HashMap.put(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;` > `java.util.HashMap.putVal(ILjava/lang/Object;Ljava/lang/Object;ZZ)Ljava/lang/Object;` > `android.window.InputTransferToken.equals(Ljava/lang/Object;)Z` > `android.window.InputTransferToken.nativeEquals(JJ)Z`
   Fix: register its natives: build `android_window_InputTransferToken.cpp` (or the JNI file that registers `android.window.InputTransferToken`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
20. **not_built** `android.os.StrictMode.isCeStorageUnlocked(I)Z`: cannot find symbol (class IStorageManager, class StrictMode).
   Path: `android.graphics.Typeface.<clinit>()V` > `android.graphics.Typeface.staticInitializer()V` > ... > `android.os.StrictMode$5.onPathAccess(Ljava/lang/String;)V` > `android.os.StrictMode.-$$Nest$smonCredentialProtectedPathAccess(Ljava/lang/String;I)V` > `android.os.StrictMode.onCredentialProtectedPathAccess(Ljava/lang/String;I)V` > `android.os.StrictMode.isCeStorageUnlocked(I)Z`
   Fix: fix the compile error the repair step worked around (report.json lists it).
21. **not_built** `android.os.UserManager.isUserUnlocked(I)Z`: cannot find symbol (variable UserManagerCache, class UserManager).
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.content.ContentResolver.acquireProvider(Landroid/net/Uri;)Landroid/content/IContentProvider;` > `android.app.ContextImpl$ApplicationContentResolver.acquireProvider(Landroid/content/Context;Ljava/lang/String;)Landroid/content/IContentProvider;` > `android.app.ActivityThread.acquireProvider(Landroid/content/Context;Ljava/lang/String;IZ)Landroid/content/IContentProvider;` > `android.os.UserManager.isUserUnlocked(I)Z`
   Fix: fix the compile error the repair step worked around (report.json lists it).
22. **native** `com.android.internal.os.ClassLoaderFactory.createClassloaderNamespace(Ljava/lang/ClassLoader;ILjava/lang/String;Ljava/lang/String;ZLjava/lang/String;Ljava/lang/String;)Ljava/lang/String;`: no registration in the built libraries.
   Path: `android.app.ActivityThread.main([Ljava/lang/String;)V` > `android.app.ActivityThread.attach(ZJ)V` > ... > `android.app.ApplicationLoaders.getClassLoaderWithSharedLibraries(Ljava/lang/String;IZLjava/lang/String;Ljava/lang/String;Ljava/lang/ClassLoader;Ljava/lang/String;Ljava/util/List;Ljava/util/List;Ljava/util/List;)Ljava/lang/ClassLoader;` > `android.app.ApplicationLoaders.getClassLoader(Ljava/lang/String;IZLjava/lang/String;Ljava/lang/String;Ljava/lang/ClassLoader;Ljava/lang/String;Ljava/lang/String;Ljava/util/List;Ljava/util/List;Ljava/util/List;)Ljava/lang/ClassLoader;` > `com.android.internal.os.ClassLoaderFactory.createClassLoader(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/ClassLoader;IZLjava/lang/String;Ljava/util/List;Ljava/util/List;Ljava/util/List;)Ljava/lang/ClassLoader;` > `com.android.internal.os.ClassLoaderFactory.createClassloaderNamespace(Ljava/lang/ClassLoader;ILjava/lang/String;Ljava/lang/String;ZLjava/lang/String;Ljava/lang/String;)Ljava/lang/String;`
   Fix: register its natives: build `com_android_internal_os_ClassLoaderFactory.cpp` (or the JNI file that registers `com.android.internal.os.ClassLoaderFactory`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
23. **native** `com.android.internal.content.om.OverlayConfig.createIdmap(Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;Z)[Ljava/lang/String;`: no registration in the built libraries.
   Path: `android.app.ActivityThread.main([Ljava/lang/String;)V` > `android.app.ActivityThread.attach(ZJ)V` > ... > `android.content.res.AssetManager.getSystem()Landroid/content/res/AssetManager;` > `android.content.res.AssetManager.createSystemAssetsInZygoteLocked(ZLjava/lang/String;)V` > `com.android.internal.content.om.OverlayConfig.createImmutableFrameworkIdmapsInZygote()[Ljava/lang/String;` > `com.android.internal.content.om.OverlayConfig.createIdmap(Ljava/lang/String;[Ljava/lang/String;[Ljava/lang/String;Z)[Ljava/lang/String;`
   Fix: register its natives: build `com_android_internal_content_om_OverlayConfig.cpp` (or the JNI file that registers `com.android.internal.content.om.OverlayConfig`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
24. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrace$Category.native_is_enabled(J)Z`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.MessageQueue.enqueueMessageLegacy(Landroid/os/Message;J)Z` > `android.os.MessageQueue.incAndTraceMessageCount(Landroid/os/Message;J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrace$Category.isEnabled()Z` > `com.android.internal.dev.perfetto.sdk.PerfettoTrace$Category.native_is_enabled(J)Z`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrace.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrace$Category`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
25. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_emit(IJLjava/lang/String;J)V`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.MessageQueue.enqueueMessageLegacy(Landroid/os/Message;J)Z` > `android.os.MessageQueue.incAndTraceMessageCount(Landroid/os/Message;J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.emit()V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_emit(IJLjava/lang/String;J)V`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
26. **not_built** `android.app.ActivityThread$ApplicationThread.handleTrustStorageUpdate()V`: cannot find symbol (variable NetworkSecurityPolicy, class ActivityThread.ApplicationThread).
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.Binder.transact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.app.ActivityThread$ApplicationThread.onTransact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.app.IApplicationThread$Stub.onTransact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.app.ActivityThread$ApplicationThread.handleTrustStorageUpdate()V`
   Fix: fix the compile error the repair step worked around (report.json lists it).
27. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Proto.native_clear_fields(J)V`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.MessageQueue.incAndTraceMessageCount(Landroid/os/Message;J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.beginProto()Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Proto.clearFields()V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Proto.native_clear_fields(J)V`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Proto`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
28. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$FieldNested.native_set_id(JJ)V`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.MessageQueue.incAndTraceMessageCount(Landroid/os/Message;J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.beginNested(J)Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$FieldNested.setId(J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$FieldNested.native_set_id(JJ)V`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$FieldNested`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
29. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field.native_set_value_string(JJLjava/lang/String;)V`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.MessageQueue.incAndTraceMessageCount(Landroid/os/Message;J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.addField(JLjava/lang/String;)Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field.setValueString(JLjava/lang/String;)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field.native_set_value_string(JJLjava/lang/String;)V`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
30. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field.native_set_value_int64(JJJ)V`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.MessageQueue.incAndTraceMessageCount(Landroid/os/Message;J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.addField(JJ)Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field.setValueInt64(JJ)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field.native_set_value_int64(JJJ)V`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
31. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrace.native_get_thread_track_uuid(J)J`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.os.MessageQueue.traceMessageCount()V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.usingThreadCounterTrack(JLjava/lang/String;)Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrace.getThreadTrackUuid(J)J` > `com.android.internal.dev.perfetto.sdk.PerfettoTrace.native_get_thread_track_uuid(J)J`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrace.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrace`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
32. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Flow.native_set_process_flow(JJ)V`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.setFlow(J)Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.addFlow(J)Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Flow.setProcessFlow(J)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Flow.native_set_process_flow(JJ)V`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Flow`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
33. **native** `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_add_arg(JJ)V`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.beginProto()Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventBuilder;` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventBuilder.addPerfettoPointerToExtra(Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventExtra$PerfettoPointer;)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.addPerfettoPointer(Lcom/android/internal/dev/perfetto/sdk/PerfettoTrackEventExtra$PerfettoPointer;)V` > `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra.native_add_arg(JJ)V`
   Fix: register its natives: build `com_android_internal_dev_perfetto_sdk_PerfettoTrackEventExtra.cpp` (or the JNI file that registers `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
34. **native** `android.view.SurfaceControl.nativeWriteToParcel(JLandroid/os/Parcel;)V`: no registration in the built libraries.
   Path: `android.graphics.Typeface.<clinit>()V` > `android.graphics.Typeface.staticInitializer()V` > ... > `android.app.IActivityManager$_Parcel.-$$Nest$smwriteTypedObject(Landroid/os/Parcel;Landroid/os/Parcelable;I)V` > `android.app.IActivityManager$_Parcel.writeTypedObject(Landroid/os/Parcel;Landroid/os/Parcelable;I)V` > `android.view.SurfaceControl.writeToParcel(Landroid/os/Parcel;I)V` > `android.view.SurfaceControl.nativeWriteToParcel(JLandroid/os/Parcel;)V`
   Fix: register its natives: build `android_view_SurfaceControl.cpp` (or the JNI file that registers `android.view.SurfaceControl`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
35. **native** `android.view.Surface.nativeWriteToParcel(JLandroid/os/Parcel;)V`: no registration in the built libraries.
   Path: `android.graphics.Typeface.<clinit>()V` > `android.graphics.Typeface.staticInitializer()V` > ... > `android.app.IActivityManager$_Parcel.-$$Nest$smwriteTypedObject(Landroid/os/Parcel;Landroid/os/Parcelable;I)V` > `android.app.IActivityManager$_Parcel.writeTypedObject(Landroid/os/Parcel;Landroid/os/Parcelable;I)V` > `android.view.Surface.writeToParcel(Landroid/os/Parcel;I)V` > `android.view.Surface.nativeWriteToParcel(JLandroid/os/Parcel;)V`
   Fix: register its natives: build `android_view_Surface.cpp` (or the JNI file that registers `android.view.Surface`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
36. **native** `android.view.Surface.nativeReadFromParcel(JLandroid/os/Parcel;)J`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.view.Surface$1.createFromParcel(Landroid/os/Parcel;)Ljava/lang/Object;` > `android.view.Surface$1.createFromParcel(Landroid/os/Parcel;)Landroid/view/Surface;` > `android.view.Surface.readFromParcel(Landroid/os/Parcel;)V` > `android.view.Surface.nativeReadFromParcel(JLandroid/os/Parcel;)J`
   Fix: register its natives: build `android_view_Surface.cpp` (or the JNI file that registers `android.view.Surface`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
37. **native** `android.os.Debug.getNativeHeapSize()J`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.app.IApplicationThread$Stub.onTransact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.app.ActivityThread$ApplicationThread.dumpMemInfoProto(Landroid/os/ParcelFileDescriptor;Landroid/os/Debug$MemoryInfo;ZZZZ[Ljava/lang/String;)V` > `android.app.ActivityThread$ApplicationThread.dumpMemInfo(Landroid/util/proto/ProtoOutputStream;Landroid/os/Debug$MemoryInfo;ZZZZ)V` > `android.os.Debug.getNativeHeapSize()J`
   Fix: register its natives: build `android_os_Debug.cpp` (or the JNI file that registers `android.os.Debug`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
38. **native** `android.os.Debug.getNativeHeapAllocatedSize()J`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.app.IApplicationThread$Stub.onTransact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.app.ActivityThread$ApplicationThread.dumpMemInfoProto(Landroid/os/ParcelFileDescriptor;Landroid/os/Debug$MemoryInfo;ZZZZ[Ljava/lang/String;)V` > `android.app.ActivityThread$ApplicationThread.dumpMemInfo(Landroid/util/proto/ProtoOutputStream;Landroid/os/Debug$MemoryInfo;ZZZZ)V` > `android.os.Debug.getNativeHeapAllocatedSize()J`
   Fix: register its natives: build `android_os_Debug.cpp` (or the JNI file that registers `android.os.Debug`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
39. **native** `android.os.Debug.getNativeHeapFreeSize()J`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.app.IApplicationThread$Stub.onTransact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.app.ActivityThread$ApplicationThread.dumpMemInfoProto(Landroid/os/ParcelFileDescriptor;Landroid/os/Debug$MemoryInfo;ZZZZ[Ljava/lang/String;)V` > `android.app.ActivityThread$ApplicationThread.dumpMemInfo(Landroid/util/proto/ProtoOutputStream;Landroid/os/Debug$MemoryInfo;ZZZZ)V` > `android.os.Debug.getNativeHeapFreeSize()J`
   Fix: register its natives: build `android_os_Debug.cpp` (or the JNI file that registers `android.os.Debug`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.
40. **native** `android.os.Debug.getBinderLocalObjectCount()I`: no registration in the built libraries.
   Path: `java.lang.VMClassLoader.<clinit>()V` > `java.lang.VMClassLoader.createBootClassPathUrlHandlers()[Llibcore/io/ClassPathURLStreamHandler;` > ... > `android.app.IApplicationThread$Stub.onTransact(ILandroid/os/Parcel;Landroid/os/Parcel;I)Z` > `android.app.ActivityThread$ApplicationThread.dumpMemInfoProto(Landroid/os/ParcelFileDescriptor;Landroid/os/Debug$MemoryInfo;ZZZZ[Ljava/lang/String;)V` > `android.app.ActivityThread$ApplicationThread.dumpMemInfo(Landroid/util/proto/ProtoOutputStream;Landroid/os/Debug$MemoryInfo;ZZZZ)V` > `android.os.Debug.getBinderLocalObjectCount()I`
   Fix: register its natives: build `android_os_Debug.cpp` (or the JNI file that registers `android.os.Debug`) into libandroid_runtime/libhwui, or an honest stub registered under ANDRUNA if its library is not built.

### Every unregistered native on the path, by class

| First rank | Phase | Class | Natives | Methods |
| ---: | --- | --- | ---: | --- |
| 1 | register, clinit | `android.view.SurfaceControl` | 55 | nativeAddTransactionCommittedListener, nativeAddTransactionCompletedListener, nativeApplyTransaction, nativeClearTransaction, nativeCopyFromSurfaceControl, nativeCreate, nativeCreateJankDataListenerWrapper, nativeCreateTransaction, ... (47 more) |
| 5 | main, clinit | `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra` | 5 | native_add_arg, native_clear_args, native_delete, native_emit, native_init |
| 7 | main, clinit | `android.view.DisplayEventReceiver` | 4 | nativeGetDisplayEventReceiverFinalizer, nativeGetLatestVsyncEventData, nativeInit, nativeScheduleVsync |
| 9 | main, clinit | `android.media.AudioSystem` | 3 | native_getMaxChannelCount, native_getMaxSampleRate, native_getMinSampleRate |
| 12 | main, clinit | `android.util.jar.StrictJarFile` | 5 | nativeClose, nativeFindEntry, nativeNextEntry, nativeOpenJarFile, nativeStartIteration |
| 13 | main, clinit | `android.view.KeyCharacterMap` | 9 | nativeEquals, nativeGetCharacter, nativeGetDisplayLabel, nativeGetEvents, nativeGetFallbackAction, nativeGetKeyboardType, nativeGetNumber, nativeReadFromParcel, ... (1 more) |
| 14 | main, clinit | `android.window.ScreenCaptureInternal` | 4 | getNativeListenerFinalizer, nativeCaptureLayers, nativeReadListenerFromParcel, nativeWriteListenerToParcel |
| 15 | main, clinit | `android.hardware.SyncFence` | 6 | nCreate, nGetDestructor, nGetFd, nGetSignalTime, nIncRef, nWait |
| 17 | main, clinit | `android.window.InputTransferToken` | 6 | nativeCreate, nativeEquals, nativeGetBinderTokenRef, nativeGetNativeInputTransferTokenFinalizer, nativeReadFromParcel, nativeWriteToParcel |
| 22 | main | `com.android.internal.os.ClassLoaderFactory` | 1 | createClassloaderNamespace |
| 23 | main | `com.android.internal.content.om.OverlayConfig` | 1 | createIdmap |
| 24 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrace$Category` | 4 | native_delete, native_init, native_is_enabled, native_register |
| 27 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Proto` | 5 | native_add_field, native_clear_fields, native_delete, native_get_extra_ptr, native_init |
| 28 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$FieldNested` | 5 | native_add_field, native_delete, native_get_extra_ptr, native_init, native_set_id |
| 29 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Field` | 5 | native_delete, native_get_extra_ptr, native_init, native_set_value_int64, native_set_value_string |
| 31 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrace` | 3 | native_activate_trigger, native_get_thread_track_uuid, native_register |
| 32 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Flow` | 4 | native_delete, native_get_extra_ptr, native_init, native_set_process_flow |
| 35 | main | `android.view.Surface` | 10 | nativeDestroy, nativeForceScopedDisconnect, nativeGetFromBlastBufferQueue, nativeGetFromSurfaceControl, nativeIsValid, nativeLockCanvas, nativeReadFromParcel, nativeRelease, ... (2 more) |
| 37 | main | `android.os.Debug` | 10 | dumpNativeHeap, dumpNativeMallocInfo, getBinderDeathObjectCount, getBinderLocalObjectCount, getBinderProxyObjectCount, getNativeHeapAllocatedSize, getNativeHeapFreeSize, getNativeHeapSize, ... (2 more) |
| 47 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$Counter` | 4 | native_delete, native_get_extra_ptr, native_init, native_set_value_int64 |
| 48 | main | `com.android.internal.dev.perfetto.sdk.PerfettoTrackEventExtra$CounterTrack` | 3 | native_delete, native_get_extra_ptr, native_init |
| 55 | main | `android.database.sqlite.SQLiteDebug` | 1 | nativeGetPagerStats |
| 57 | main | `android.hardware.display.DisplayManagerGlobal` | 1 | nSignalNativeCallbacks |
| 60 | main | `android.os.PerformanceHintManager` | 1 | nativeAcquireManager |
| 61 | main | `android.hardware.SystemSensorManager` | 5 | nativeClassInit, nativeCreate, nativeGetDefaultDeviceSensorAtIndex, nativeGetRuntimeSensors, nativeRegisterClientListener |
| 72 | main | `com.android.internal.os.DebugStore` | 3 | beginEventNative, endEventNative, recordEventNative |
| 78 | main | `android.os.SharedMemory` | 1 | nGetSize |
| 80 | main | `com.android.internal.dev.perfetto.sdk.PerfettoNativeMemoryCleaner` | 1 | applyNativeFunction |
| 100 | main | `android.hardware.HardwareBuffer` | 4 | nEstimateSize, nGetUsage, nReadHardwareBufferFromParcel, nWriteHardwareBufferToParcel |
| 101 | main | `android.database.sqlite.SQLiteConnection` | 16 | nativeBindBlob, nativeBindDouble, nativeBindLong, nativeBindNull, nativeBindString, nativeExecuteForCursorWindow, nativeExecuteForLong, nativeFinalizeStatement, ... (8 more) |
| 106 | main | `android.database.CursorWindow` | 8 | nativeCreate, nativeCreateFromParcel, nativeDispose, nativeGetLong, nativeGetName, nativeGetNumRows, nativeGetString, nativeWriteToParcel |
| 112 | main | `android.view.InputChannel` | 6 | nativeDispose, nativeGetName, nativeGetToken, nativeIsValid, nativeReadFromParcel, nativeWriteToParcel |
| 125 | main | `android.view.MotionEvent` | 36 | nativeAxisToString, nativeCopy, nativeFindPointerIndex, nativeGetAction, nativeGetActionButton, nativeGetAxisValue, nativeGetButtonState, nativeGetClassification, ... (28 more) |
| 138 | main | `android.view.KeyEvent` | 2 | nativeKeyCodeToString, nativeNextId |
| 140 | main | `android.tracing.perfetto.Producer` | 1 | nativePerfettoProducerInit |
| 141 | main | `android.tracing.perfetto.DataSource` | 8 | nativeCreate, nativeGetPerfettoDsInstanceIndex, nativeGetPerfettoInstanceLocked, nativePerfettoDsTraceIterateBegin, nativePerfettoDsTraceIterateBreak, nativePerfettoDsTraceIterateNext, nativeRegisterDataSource, nativeWritePackets |
| 145 | main | `android.os.incremental.IncrementalManager` | 2 | nativeIsIncrementalFd, nativeUnsafeGetFileSignature |
| 146 | main | `com.android.internal.security.VerityUtils` | 1 | measureFsverityNative |
| 167 | main | `com.android.internal.protolog.ProtoLogNative` | 2 | init, log |
| 168 | main | `android.util.MemoryIntArray` | 2 | nativeClose, nativeGet |
| 182 | main | `android.tracing.perfetto.TracingContext` | 4 | nativeGetCustomTls, nativeGetIncrementalState, nativeSetCustomTls, nativeSetIncrementalState |
| 192 | main | `android.view.InputEventReceiver` | 7 | nativeConsumeBatchedInputEvents, nativeDispose, nativeDump, nativeFinishInputEvent, nativeGetFrameMetricsObserver, nativeGetToken, nativeInit |
| 199 | main | `android.graphics.BLASTBufferQueue` | 9 | nativeCreate, nativeDestroy, nativeGetSurface, nativeIsSameSurfaceControl, nativeSetApplyToken, nativeSetTransactionHangCallback, nativeStopContinuousSyncTransaction, nativeSyncNextTransaction, ... (1 more) |
| 200 | main | `com.android.internal.util.VirtualRefBasePtr` | 2 | nDecStrong, nIncStrong |
| 201 | main | `android.view.InputQueue` | 4 | nativeDispose, nativeInit, nativeSendKeyEvent, nativeSendMotionEvent |
| 240 | main | `android.animation.PropertyValuesHolder` | 4 | nCallFloatMethod, nCallIntMethod, nGetFloatMethod, nGetIntMethod |
| 251 | main | `android.view.VelocityTracker` | 5 | nativeAddMovement, nativeClear, nativeComputeCurrentVelocity, nativeGetVelocity, nativeInitialize |
| 297 | main | `android.database.sqlite.SQLiteGlobal` | 1 | nativeReleaseMemory |
| 299 | main | `android.view.InputEventSender` | 5 | nativeDispose, nativeGetToken, nativeInit, nativeSendKeyEvent, nativeSendMotionEvent |

### Methods not built on the path

| Rank | Phase | What | Why |
| ---: | --- | --- | --- |
| 3 | main | `android.net.ConnectivityFrameworkInitializerTiramisu.registerServiceWrappers()V` | cannot find symbol (method isAtLeastV(), class SdkLevel) |
| 4 | main | `android.telecom.TelecomFrameworkInitializer.registerServiceWrapper()V` | constructor TelecomManager in class TelecomManager cannot be applied to given types; |
| 8 | main | `com.android.modules.utils.build.UnboundedSdkLevel.setOf([Ljava/lang/String;)Ljava/util/Set;` | cannot find symbol (method isAtLeastR(), class SdkLevel) |
| 20 | main | `android.os.StrictMode.isCeStorageUnlocked(I)Z` | cannot find symbol (class IStorageManager, class StrictMode) |
| 21 | main | `android.os.UserManager.isUserUnlocked(I)Z` | cannot find symbol (variable UserManagerCache, class UserManager) |
| 26 | main | `android.app.ActivityThread$ApplicationThread.handleTrustStorageUpdate()V` | cannot find symbol (variable NetworkSecurityPolicy, class ActivityThread.ApplicationThread) |
| 45 | main | `android.os.storage.StorageManager.<init>(Landroid/content/Context;Landroid/os/Looper;)V` | package IStorageManager does not exist |
| 46 | main | `android.security.net.config.NetworkSecurityConfig.defaultDomainEncryptionMode()I` | cannot find symbol (variable DOMAIN_ENCRYPTION_MODE_OPPORTUNISTIC, class NetworkSecurityConfig) |
| 58 | main | `android.media.MediaRouter$Static.<init>(Landroid/content/Context;)V` | package IAudioService does not exist |
| 59 | main | `android.media.MediaRouter$Static.startMonitoringRoutes(Landroid/content/Context;)V` | cannot find symbol (variable mAudioService, class Static) |
| 65 | main | `com.android.internal.telecom.DependencyAdapter.createTelecomManager(Landroid/content/Context;)Landroid/telecom/TelecomManager;` | constructor TelecomManager in class TelecomManager cannot be applied to given types; |
| 66 | main | `android.media.session.MediaSessionManager.<init>(Landroid/content/Context;)V` | package ISessionManager does not exist |
| 67 | main | `android.security.net.config.NetworkSecurityConfig$Builder.setDomainEncryptionMode(Ljava/lang/String;)Landroid/security/net/config/NetworkSecurityConfig$Builder;` | cannot find symbol (variable DOMAIN_ENCRYPTION_MODE_DISABLED, class Builder) |
| 79 | main | `android.os.UserManager.isUserUnlockingOrUnlocked(I)Z` | cannot find symbol (variable UserManagerCache, class UserManager) |
| 103 | main | `android.media.AudioPlaybackConfiguration.writeToParcel(Landroid/os/Parcel;I)V` | cannot find symbol (method getIPlayer(), variable ips of type IPlayerShell) |
| 104 | main | `com.android.internal.pm.pkg.component.AconfigFlags.<init>()V` | cannot find symbol (variable DeviceProtos, class AconfigFlags) |
| 111 | main | `android.media.AudioPlaybackConfiguration.<init>(Landroid/os/Parcel;)V` | cannot find symbol (class IPlayer, class AudioPlaybackConfiguration) |
| 194 | main | `com.android.modules.expresslog.Counter.logIncrementWithUid(Ljava/lang/String;IJ)V` | cannot find symbol (variable MetricIds, class Counter) |
| 196 | main | `android.graphics.Paint.resetElegantTextHeight()V` | cannot find symbol (variable DEPRECATE_UI_FONT, class Paint) |
| 204 | main | `com.android.modules.expresslog.Counter.logIncrement(Ljava/lang/String;J)V` | cannot find symbol (variable MetricIds, class Counter) |
| 256 | main | `android.media.AudioManager.adjustSuggestedStreamVolume(III)V` | cannot find symbol (class IAudioService, class AudioManager) |
| 258 | main | `android.text.util.Linkify.gatherTelLinks(Ljava/util/ArrayList;Landroid/text/Spannable;Landroid/content/Context;)V` | cannot find symbol (class PhoneNumberUtil, class Linkify) |
| 263 | main | `android.media.AudioManager.areNavigationRepeatSoundEffectsEnabled()Z` | cannot find symbol (method getService(), class AudioManager) |
| 264 | main | `android.media.AudioManager.playSoundEffect(II)V` | cannot find symbol (class IAudioService, class AudioManager) |
| 271 | main | `android.media.session.MediaSessionManager.dispatchVolumeKeyEventInternal(Landroid/view/KeyEvent;IZZ)V` | cannot find symbol (variable mService, class MediaSessionManager) |
| 272 | main | `android.media.session.MediaSessionManager.dispatchMediaKeyEventInternal(Landroid/view/KeyEvent;ZZ)V` | cannot find symbol (variable mService, class MediaSessionManager) |
| 278 | main | `android.text.Html.fromHtml(Ljava/lang/String;ILandroid/text/Html$ImageGetter;Landroid/text/Html$TagHandler;)Landroid/text/Spanned;` | cannot find symbol (class Parser, class Html) |
| 304 | main | `android.os.storage.StorageManager.mkdirs(Ljava/io/File;)V` | cannot find symbol (variable mStorageManager, class StorageManager) |
| 305 | main | `android.os.storage.StorageManager.fixupAppDir(Ljava/io/File;)V` | cannot find symbol (variable mStorageManager, class StorageManager) |
| 306 | main | `android.widget.TextView.setFallbackLineSpacing(Z)V` | cannot find symbol (variable BORINGLAYOUT_FALLBACK_LINESPACING, class TextView) |
| 307 | main | `android.media.session.MediaSessionManager.dispatchVolumeKeyEventToSessionAsSystemService(Landroid/view/KeyEvent;Landroid/media/session/MediaSession$Token;)V` | cannot find symbol (variable mService, class MediaSessionManager) |
| 308 | main | `android.media.session.MediaSessionManager.dispatchMediaKeyEventToSessionAsSystemService(Landroid/view/KeyEvent;Landroid/media/session/MediaSession$Token;)Z` | cannot find symbol (variable mService, class MediaSessionManager) |
| 314 | main | `android.widget.TextView.<init>(Landroid/content/Context;Landroid/util/AttributeSet;II)V` | cannot find symbol (variable BORINGLAYOUT_FALLBACK_LINESPACING, class TextView) |

### Classes and methods missing on the path

| Rank | Phase | What | Why |
| ---: | --- | --- | --- |
| 329 | main | `android.provider.DeviceConfig` | call of getBoolean |
| 330 | main | `android.net.ConnectivityManager` | type reference |
| 331 | main | `android.net.ProxyInfo` | call of getHost |
| 332 | main | `android.net.InetAddresses` | call of parseNumericAddress |
| 333 | main | `android.os.flagging.AconfigPackage` | type reference |
| 334 | main | `android.bluetooth.BluetoothDevice` | type reference |
| 335 | main | `android.util.StatsEvent` | call of newBuilder |
| 336 | main | `android.util.StatsEvent$Builder` | call of setAtomId |
| 337 | main | `android.util.StatsLog` | call of write |
| 338 | main | `android.provider.MediaStore` | call of scanFile |
| 339 | main | `android.provider.DeviceConfig$Properties` | call of getInt |

### Services looked up that nothing registers

| Rank | Phase | What | Why |
| ---: | --- | --- | --- |
| 340 | main | `network_management` | ServiceManager.getService |
| 341 | main | `platform_compat` | ServiceManager.getService |
| 342 | main | `clipboard` | ServiceManager.getServiceOrThrow |
| 343 | main | `trust` | ServiceManager.getServiceOrThrow |
| 344 | main | `notification` | ServiceManager.getServiceOrThrow |
| 345 | main | `people` | ServiceManager.getServiceOrThrow |
| 346 | main | `search` | ServiceManager.getServiceOrThrow |
| 347 | main | `system_config` | ServiceManager.getService |
| 348 | main | `telephony.registry` | ServiceManager.getService |
| 349 | main | `uimode` | ServiceManager.getServiceOrThrow |
| 350 | main | `vibrator_manager` | ServiceManager.getService |
| 351 | main | `multisensory_manager` | ServiceManager.getService |
| 352 | main | `theme` | ServiceManager.getServiceOrThrow |
| 353 | main | `launcherapps` | ServiceManager.getService |
| 354 | main | `consumer_ir` | ServiceManager.getServiceOrThrow |
| 355 | main | `network_score` | ServiceManager.getServiceOrThrow |
| 356 | main | `media_projection` | ServiceManager.getService |
| 357 | main | `broadcastradio` | ServiceManager.getServiceOrThrow |
| 358 | main | `contextual_search` | ServiceManager.getService |
| 359 | main | `slice` | ServiceManager.getServiceOrThrow |
| 360 | main | `time_detector` | ServiceManager.getServiceOrThrow |
| 361 | main | `time_zone_detector` | ServiceManager.getServiceOrThrow |
| 362 | main | `legacy_permission` | ServiceManager.getServiceOrThrow |
| 363 | main | `permission_checker` | ServiceManager.getServiceOrThrow |
| 364 | main | `lights` | ServiceManager.getServiceOrThrow |
| 365 | main | `app_hibernation` | ServiceManager.getService |
| 366 | main | `dreams` | ServiceManager.getServiceOrThrow |
| 367 | main | `color_display` | ServiceManager.getServiceOrThrow |
| 368 | main | `textservices` | ServiceManager.getServiceOrThrow |
| 369 | main | `device_state` | ServiceManager.getService |
| 370 | main | `com.android.net.IProxyService` | ServiceManager.getService |
| 371 | main | `accessibility` | ServiceManager.getService |
| 372 | main | `uri_grants` | ServiceManager.getService |
| 373 | main | `location` | ServiceManager.getServiceOrThrow |
| 374 | main | `lock_settings` | ServiceManager.getService |
| 375 | main | `account` | ServiceManager.getService |
| 376 | main | `content` | ServiceManager.getService |
| 377 | main | `protolog_configuration` | ServiceManager.getService |
| 378 | main | `sensitive_content_protection_service` | ServiceManager.getService |
| 379 | main | `graphicsstats` | ServiceManager.getService |
| 380 | main | `textclassification` | ServiceManager.getServiceOrThrow |
| 381 | main | `content_capture` | ServiceManager.getService |
| 382 | main | `connectivity` | ServiceManager.getService |
| 383 | main | `voiceinteraction` | ServiceManager.getService |
