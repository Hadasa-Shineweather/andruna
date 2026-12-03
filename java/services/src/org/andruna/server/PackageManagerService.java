package org.andruna.server;

import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.IPackageManager;
import android.content.pm.PackageInfo;
import android.content.pm.ProviderInfo;
import android.content.pm.ResolveInfo;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIPackageManager;

import java.util.List;

/**
 * {@code package}: package queries from the packages sysd announced, parsed
 * by the framework's parser ({@link Packages}).
 *
 * <p>Implemented: getPackageInfo, getApplicationInfo, getActivityInfo,
 * getProviderInfo, resolveContentProvider (the providers of announced
 * packages), getInstalledPackages, getInstalledApplications,
 * queryIntentActivities (sysd announces every installed package),
 * getPackagesForUid, getNameForUid (the platform and the WebView provider,
 * {@link WebViewPackage}, are system packages sysd does not announce),
 * resolveIntent (explicit components and a package's launcher activity),
 * hasSystemFeature (the features of
 * {@link SystemFeatures}). Every
 * other method is Android's unsupported path ({@link Coverage}).
 */
public final class PackageManagerService extends UnsupportedIPackageManager {
    public static final String NAME = "package";
    private final Packages mPackages;
    private final Control mControl;
    private final Coverage mCoverage;

    public PackageManagerService(Packages packages, Control control) {
        super(Permissions.Enforcer.INSTANCE);
        mPackages = packages;
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), IPackageManager.Stub.class);
    }

    public Coverage coverage() {
        return mCoverage;
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    @Override
    public PackageInfo getPackageInfo(String packageName, long flags, int userId) {
        return mPackages.packageInfo(packageName, (int) flags);
    }

    @Override
    public ApplicationInfo getApplicationInfo(String packageName, long flags, int userId) {
        return mPackages.applicationInfo(packageName, (int) flags);
    }

    @Override
    public ActivityInfo getActivityInfo(ComponentName className, long flags, int userId) {
        return mPackages.activityInfo(className, (int) flags);
    }

    @Override
    public android.content.pm.ServiceInfo getServiceInfo(ComponentName className, long flags,
            int userId) {
        return mPackages.serviceInfo(className, (int) flags);
    }

    @Override
    public int getComponentEnabledSetting(ComponentName componentName, int userId) {
        // No component's state is ever changed (setComponentEnabledSetting is
        // not implemented): every component has its manifest's state.
        if (componentName == null || mPackages.get(componentName.getPackageName()) == null) {
            throw new IllegalArgumentException("Unknown component: " + componentName);
        }
        return android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DEFAULT;
    }
    @Override
    public ProviderInfo getProviderInfo(ComponentName className, long flags, int userId) {
        return mPackages.providerInfo(className, (int) flags);
    }

    @Override
    public ProviderInfo resolveContentProvider(String name, long flags, int userId) {
        return mPackages.resolveProvider(name, (int) flags);
    }

    @Override
    public android.content.pm.PackageInfoList getInstalledPackages(long flags,
            int userId) {
        List<PackageInfo> out = new java.util.ArrayList<>();
        for (String name : mPackages.names()) {
            PackageInfo pi = mPackages.packageInfo(name, (int) flags);
            if (pi != null) {
                out.add(pi);
            }
        }
        return new android.content.pm.PackageInfoList(out);
    }

    @Override
    public android.content.pm.ParceledListSlice<ApplicationInfo> getInstalledApplications(
            long flags, int userId) {
        List<ApplicationInfo> out = new java.util.ArrayList<>();
        for (String name : mPackages.names()) {
            ApplicationInfo ai = mPackages.applicationInfo(name, (int) flags);
            if (ai != null) {
                out.add(ai);
            }
        }
        return new android.content.pm.ParceledListSlice<>(out);
    }

    @Override
    public String[] getPackagesForUid(int uid) {
        if (uid == android.os.Process.SYSTEM_UID) {
            // The platform and the built-in WebView provider (ADR 0144).
            return WebViewPackage.installed()
                    ? new String[] {Packages.FRAMEWORK, WebViewPackage.NAME}
                    : new String[] {Packages.FRAMEWORK};
        }
        List<Control.Pkg> p = mControl.packagesForUid(uid);
        if (p.isEmpty()) {
            return null;
        }
        String[] out = new String[p.size()];
        for (int i = 0; i < out.length; i++) {
            out[i] = p.get(i).name;
        }
        return out;
    }

    @Override
    public String getNameForUid(int uid) {
        String[] p = getPackagesForUid(uid);
        return p != null && p.length > 0 ? p[0] : null;
    }

    @Override
    public ResolveInfo resolveIntent(Intent intent, String resolvedType, long flags, int userId) {
        ComponentName c = intent.getComponent();
        if (c == null && intent.getPackage() != null
                && Intent.ACTION_MAIN.equals(intent.getAction())
                && intent.hasCategory(Intent.CATEGORY_LAUNCHER)) {
            c = mPackages.resolve(intent.getPackage(), null);
        }
        if (c == null) {
            return null;
        }
        ActivityInfo ai = mPackages.activityInfo(c, (int) flags);
        if (ai == null) {
            return null;
        }
        ResolveInfo ri = new ResolveInfo();
        ri.activityInfo = ai;
        return ri;
    }

    @Override
    public boolean hasSystemFeature(String name, int version) {
        // Only what Andruna backs (docs/spec/06-compatibility-policy.md,
        // rule 3): see SystemFeatures.
        return SystemFeatures.has(name, version);
    }

    @Override
    public android.content.pm.ParceledListSlice queryIntentServices(Intent intent,
            String resolvedType, long flags, int userId) {
        return new android.content.pm.ParceledListSlice<>(
                mPackages.query(intent, resolvedType, (int) flags, true, false));
    }

    @Override
    public ResolveInfo resolveService(Intent intent, String resolvedType, long flags,
            int userId) {
        List<ResolveInfo> r = mPackages.query(intent, resolvedType, (int) flags, true, false);
        return r.isEmpty() ? null : r.get(0);
    }

    @Override
    public android.content.pm.ParceledListSlice queryIntentActivities(Intent intent,
            String resolvedType, long flags, int userId) {
        boolean defaultOnly = (flags & android.content.pm.PackageManager.MATCH_DEFAULT_ONLY) != 0;
        return new android.content.pm.ParceledListSlice<>(
                mPackages.query(intent, resolvedType, (int) flags, false, defaultOnly));
    }
}
