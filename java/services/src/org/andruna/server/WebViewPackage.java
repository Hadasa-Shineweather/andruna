package org.andruna.server;

import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.os.Build;
import android.os.Process;
import android.os.SystemClock;
import android.util.Slog;

import java.io.File;
import java.lang.reflect.Method;

/**
 * The WebView provider package, {@code org.andruna.webkit}
 * (docs/decisions/0144): what the package manager and {@code webviewupdate}
 * answer for the system's built-in provider, andruna-webkit.jar on
 * WebView2 (ADR 0116).
 *
 * <p>The package exists while a WebView2 runtime is installed: its
 * {@code versionName} is the runtime's Chromium version, the same one the
 * provider's default user agent carries ({@code org.andruna.webkit.RuntimeInfo},
 * loaded here from the jar and run through the host in this process, as in
 * an app's process), its version code Chromium's scheme
 * ({@link WebViewVersion}). Without a runtime (or without the jar) there is
 * no provider package, as on an Android device without a WebView provider.
 *
 * <p>A system package of the platform: uid 1000, signed like the platform
 * ({@link PlatformPackage}), its code the jar and its native library
 * directory the provider's.
 */
final class WebViewPackage {
    private static final String TAG = "AndrunaWebViewPackage";

    static final String NAME = "org.andruna.webkit";
    static final String LABEL = "Andruna WebView";
    /** As patches/frameworks/base/0008 loads the provider. */
    static final String JAR = "/system/framework/andruna-webkit.jar";
    static final String LIBS = "/system/lib64/andruna";
    private static final String RUNTIME_INFO = "org.andruna.webkit.RuntimeInfo";
    /** How long an answer about the runtime is reused (a runtime update shows after it). */
    private static final long CACHE_MS = 5000;

    private static Method sVersionMethod;
    private static boolean sLoadTried;
    private static String sVersion;
    private static long sVersionAt = -1;

    private WebViewPackage() {}

    private static synchronized Method versionMethod() {
        if (sLoadTried) return sVersionMethod;
        sLoadTried = true;
        if (!new File(JAR).isFile()) {
            Slog.i(TAG, JAR + " is not installed: no WebView provider");
            return null;
        }
        try {
            ClassLoader loader = new dalvik.system.PathClassLoader(JAR, LIBS,
                    WebViewPackage.class.getClassLoader());
            sVersionMethod = Class.forName(RUNTIME_INFO, false, loader).getMethod("version");
        } catch (ReflectiveOperationException | LinkageError e) {
            Slog.w(TAG, "cannot load " + RUNTIME_INFO + " from " + JAR, e);
        }
        return sVersionMethod;
    }

    /** The installed WebView2 runtime's version, or null without a runtime. */
    static synchronized String version() {
        long now = SystemClock.elapsedRealtime();
        if (sVersionAt >= 0 && now - sVersionAt < CACHE_MS) return sVersion;
        String v = null;
        Method m = versionMethod();
        if (m != null) {
            try {
                Object r = m.invoke(null);
                v = r instanceof String ? WebViewVersion.numeric((String) r) : null;
            } catch (ReflectiveOperationException | LinkageError | RuntimeException e) {
                Slog.w(TAG, "cannot read the WebView2 runtime's version", e);
            }
        }
        sVersion = v;
        sVersionAt = now;
        return v;
    }

    static boolean installed() {
        return version() != null;
    }

    static ApplicationInfo applicationInfo() {
        ApplicationInfo ai = new ApplicationInfo();
        ai.packageName = NAME;
        ai.processName = NAME;
        ai.uid = Process.SYSTEM_UID;
        ai.flags = ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_HAS_CODE
                | ApplicationInfo.FLAG_INSTALLED;
        ai.targetSdkVersion = Build.VERSION.SDK_INT;
        ai.minSdkVersion = Build.VERSION.SDK_INT;
        ai.enabled = true;
        ai.nonLocalizedLabel = LABEL;
        ai.sourceDir = JAR;
        ai.publicSourceDir = JAR;
        ai.nativeLibraryDir = LIBS;
        ai.dataDir = "/data/user/" + Packages.USER + "/" + NAME;
        ai.credentialProtectedDataDir = ai.dataDir;
        ai.deviceProtectedDataDir = "/data/user_de/" + Packages.USER + "/" + NAME;
        return ai;
    }

    static PackageInfo packageInfo(String version, int flags) {
        PackageInfo pi = new PackageInfo();
        pi.packageName = NAME;
        pi.versionName = version;
        pi.setLongVersionCode(WebViewVersion.versionCode(version));
        pi.applicationInfo = applicationInfo();
        pi.firstInstallTime = 0;
        pi.lastUpdateTime = 0;
        PlatformPackage.sign(pi, flags);
        return pi;
    }
}
