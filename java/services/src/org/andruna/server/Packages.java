package org.andruna.server;

import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageParser;
import android.content.pm.pkg.FrameworkPackageUserState;
import android.os.Build;
import android.os.Process;
import android.util.Slog;

import java.io.File;
import java.util.Collections;
import java.util.HashMap;
import java.util.Map;

/**
 * The installed packages as the framework sees them: each APK parsed with
 * the framework's own parser (PackageParser), with Andruna's paths and the
 * uid andruna-pkg assigned (sysd's control lines). Package code is at
 * {@code /data/app/<package>} in every process (sysd mounts the package's
 * code directory there), data at {@code /data/user/0/<package>} and
 * {@code /data/user_de/0/<package>}.
 */
public final class Packages {
    private static final String TAG = "AndrunaPackages";
    public static final String FRAMEWORK = "android";
    public static final String FRAMEWORK_RES = "/system/framework/framework-res.apk";
    public static final int USER = 0;

    private final Control mControl;
    private final Map<String, PackageParser.Package> mParsed = new HashMap<>();

    public Packages(Control control) {
        mControl = control;
    }

    public static String codeDir(String pkg) {
        return "/data/app/" + pkg;
    }

    /** The ABI directory name of this machine's native code. */
    public static String abi() {
        return Build.SUPPORTED_64_BIT_ABIS.length > 0 ? Build.SUPPORTED_64_BIT_ABIS[0] : "x86_64";
    }

    /** The parsed package, or null when it is not known or not parsable. */
    public synchronized PackageParser.Package get(String name) {
        PackageParser.Package p = mParsed.get(name);
        if (p != null) {
            return p;
        }
        String apk;
        if (FRAMEWORK.equals(name)) {
            apk = FRAMEWORK_RES;
        } else if (mControl.pkg(name) != null) {
            apk = codeDir(name) + "/base.apk";
        } else {
            return null;
        }
        try {
            p = new PackageParser().parsePackage(new File(apk), 0);
        } catch (PackageParser.PackageParserException e) {
            Slog.w(TAG, "cannot parse " + apk, e);
            return null;
        }
        mParsed.put(name, p);
        return p;
    }

    public int uid(String name) {
        if (FRAMEWORK.equals(name)) {
            return Process.SYSTEM_UID;
        }
        Control.Pkg k = mControl.pkg(name);
        return k != null ? k.uid : -1;
    }

    /** Fills Andruna's paths and the uid into {@code ai} (a copy of the parser's). */
    void fix(ApplicationInfo ai) {
        if (ai == null) {
            return;
        }
        String name = ai.packageName;
        ai.uid = uid(name);
        if (FRAMEWORK.equals(name)) {
            ai.sourceDir = FRAMEWORK_RES;
            ai.publicSourceDir = FRAMEWORK_RES;
            ai.dataDir = "/data/system";
            ai.credentialProtectedDataDir = "/data/system";
            ai.deviceProtectedDataDir = "/data/system";
            return;
        }
        String code = codeDir(name);
        ai.sourceDir = code + "/base.apk";
        ai.publicSourceDir = ai.sourceDir;
        if (ai.splitNames != null) {
            ai.splitSourceDirs = new String[ai.splitNames.length];
            for (int i = 0; i < ai.splitNames.length; i++) {
                ai.splitSourceDirs[i] = code + "/split_" + ai.splitNames[i] + ".apk";
            }
            ai.splitPublicSourceDirs = ai.splitSourceDirs;
        }
        ai.nativeLibraryRootDir = code + "/lib";
        ai.nativeLibraryDir = code + "/lib/" + abi();
        ai.primaryCpuAbi = abi();
        ai.dataDir = "/data/user/" + USER + "/" + name;
        ai.credentialProtectedDataDir = ai.dataDir;
        ai.deviceProtectedDataDir = "/data/user_de/" + USER + "/" + name;
        if (ai.processName == null) {
            ai.processName = name;
        }
    }

    public ApplicationInfo applicationInfo(String name, int flags) {
        PackageParser.Package p = get(name);
        if (p == null) {
            return null;
        }
        ApplicationInfo ai = new ApplicationInfo(PackageParser.generateApplicationInfo(
                p, flags, FrameworkPackageUserState.DEFAULT, USER));
        fix(ai);
        return ai;
    }

    public PackageInfo packageInfo(String name, int flags) {
        PackageParser.Package p = get(name);
        if (p == null) {
            return null;
        }
        PackageInfo pi = PackageParser.generatePackageInfo(p, new int[0], flags, 0, 0,
                Collections.emptySet(), FrameworkPackageUserState.DEFAULT, USER);
        if (pi == null) {
            return null;
        }
        if (pi.applicationInfo == null) {
            pi.applicationInfo = applicationInfo(name, flags);
        } else {
            fix(pi.applicationInfo);
        }
        if (pi.activities != null) {
            for (ActivityInfo a : pi.activities) {
                a.applicationInfo = pi.applicationInfo;
            }
        }
        return pi;
    }

    /** The activity of {@code component}, or null. */
    public ActivityInfo activityInfo(ComponentName component, int flags) {
        PackageParser.Package p = get(component.getPackageName());
        if (p == null) {
            return null;
        }
        for (PackageParser.Activity a : p.activities) {
            if (a.info.name.equals(component.getClassName())) {
                ActivityInfo ai = PackageParser.generateActivityInfo(a, flags,
                        FrameworkPackageUserState.DEFAULT, USER);
                if (ai == null) {
                    return null;
                }
                ai = new ActivityInfo(ai);
                ai.applicationInfo = applicationInfo(component.getPackageName(), flags);
                return ai;
            }
        }
        return null;
    }

    /**
     * The activity of {@code pkg} an intent starts: its component, or the
     * first activity whose filter matches; null when none does.
     */
    public ComponentName resolveIntent(String pkg, Intent intent, String resolvedType) {
        ComponentName cn = intent.getComponent();
        if (cn != null) {
            return cn.getPackageName().equals(pkg) && activityInfo(cn, 0) != null ? cn : null;
        }
        PackageParser.Package p = get(pkg);
        if (p == null) {
            return null;
        }
        for (PackageParser.Activity a : p.activities) {
            for (PackageParser.ActivityIntentInfo f : a.intents) {
                if (f.match(intent.getAction(), resolvedType, intent.getScheme(),
                        intent.getData(), intent.getCategories(), "AndrunaPackages") >= 0) {
                    return new ComponentName(pkg, a.info.name);
                }
            }
        }
        return null;
    }

    /**
     * The activity {@code name} names in {@code pkg} ({@code .Main},
     * {@code Main} or a full class name), or its launcher activity
     * (MAIN/LAUNCHER) when {@code name} is null.
     */
    public ComponentName resolve(String pkg, String name) {
        PackageParser.Package p = get(pkg);
        if (p == null) {
            return null;
        }
        if (name != null) {
            String cls = name.startsWith(".") ? pkg + name
                    : name.contains(".") ? name : pkg + "." + name;
            for (PackageParser.Activity a : p.activities) {
                if (a.info.name.equals(cls)) {
                    return new ComponentName(pkg, cls);
                }
            }
            return null;
        }
        for (PackageParser.Activity a : p.activities) {
            for (PackageParser.ActivityIntentInfo f : a.intents) {
                if (f.hasAction(Intent.ACTION_MAIN) && f.hasCategory(Intent.CATEGORY_LAUNCHER)) {
                    return new ComponentName(pkg, a.info.name);
                }
            }
        }
        return null;
    }
}
