package org.andruna.server;

import android.app.ILocaleManager;
import android.app.LocaleConfig;
import android.os.Binder;
import android.os.LocaleList;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedILocaleManager;

import java.util.HashMap;
import java.util.Map;

/**
 * {@code locale} (ADR 0139): the system locales are Windows' languages (the
 * system server's default locale list, which {@link SystemServer} sets
 * from {@code ro.andruna.locales}, sysd's list of Windows' preferred
 * languages); an app's own locales ({@code
 * LocaleManager.setApplicationLocales}, the per-app language of Android 13)
 * are kept by package and returned by {@code getApplicationLocales}. An
 * app may set and read only its own (a caller naming another package gets
 * Android's SecurityException).
 *
 * <p>Kept for the system server's life: a restart forgets them, and the
 * running app's configuration is not changed by the call (an app that sets
 * them recreates its activities with AppCompat, which applies them in the
 * app). Recorded in docs/plan/quality-debt.md.
 */
public final class LocaleManagerService extends UnsupportedILocaleManager {
    public static final String NAME = "locale";

    private final Coverage mCoverage;
    private final Control mControl;
    private final Map<String, LocaleList> mApp = new HashMap<>();
    private final Map<String, LocaleConfig> mOverride = new HashMap<>();

    public LocaleManagerService(Control control) {
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), ILocaleManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    private void check(String packageName) {
        Callers.checkPackage(mControl, Binder.getCallingUid(), packageName);
    }

    @Override
    public void setApplicationLocales(String packageName, int userId, LocaleList locales,
            boolean fromDelegate) {
        check(packageName);
        synchronized (mApp) {
            if (locales == null || locales.isEmpty()) {
                mApp.remove(packageName);
            } else {
                mApp.put(packageName, locales);
            }
        }
    }

    @Override
    public LocaleList getApplicationLocales(String packageName, int userId) {
        check(packageName);
        synchronized (mApp) {
            LocaleList l = mApp.get(packageName);
            return l != null ? l : LocaleList.getEmptyLocaleList();
        }
    }

    @Override
    public LocaleList getSystemLocales() {
        return LocaleList.getDefault();
    }

    @Override
    public void setOverrideLocaleConfig(String packageName, int userId, LocaleConfig config) {
        check(packageName);
        synchronized (mOverride) {
            if (config == null) {
                mOverride.remove(packageName);
            } else {
                mOverride.put(packageName, config);
            }
        }
    }

    @Override
    public LocaleConfig getOverrideLocaleConfig(String packageName, int userId) {
        check(packageName);
        synchronized (mOverride) {
            return mOverride.get(packageName);
        }
    }

    /** {@code package-reset}: the package's locales are forgotten. */
    public Map<String, Integer> forgetPackage(String packageName) {
        Map<String, Integer> m = new HashMap<>();
        synchronized (mApp) {
            if (mApp.remove(packageName) != null) {
                m.put("app locales", 1);
            }
        }
        synchronized (mOverride) {
            mOverride.remove(packageName);
        }
        return m;
    }
}
