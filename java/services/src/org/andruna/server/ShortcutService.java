package org.andruna.server;

import android.content.Intent;
import android.content.IntentSender;
import android.content.pm.IShortcutService;
import android.content.pm.ParceledListSlice;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.content.res.Resources;
import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.SystemClock;

import org.andruna.server.gen.UnsupportedIShortcutService;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * {@code shortcut}: an app's dynamic shortcuts, kept for the app while the
 * system server runs (set, add, update, remove, disable, enable, and read
 * back with getShortcuts). Nothing shows them yet: Andruna has no launcher
 * that lists shortcuts, and pinning is not supported
 * ({@code isRequestPinItemSupported} is false, as on a device whose
 * launcher cannot pin; {@code requestPinShortcut} returns false). Manifest
 * shortcuts are not read. Calls are not rate limited (Android does not
 * limit a foreground app either). See docs/plan/quality-debt.md.
 *
 * <p>Implemented: setDynamicShortcuts, addDynamicShortcuts,
 * pushDynamicShortcut, updateShortcuts, removeDynamicShortcuts,
 * removeAllDynamicShortcuts, removeLongLivedShortcuts, disableShortcuts,
 * enableShortcuts, getShortcuts, getMaxShortcutCountPerActivity,
 * getRemainingCallCount, getRateLimitResetTime, getIconMaxDimensions,
 * reportShortcutUsed, isRequestPinItemSupported, requestPinShortcut,
 * createShortcutResultIntent, onApplicationActive. Other methods: Android's
 * unsupported path.
 */
public final class ShortcutService extends UnsupportedIShortcutService {
    public static final String NAME = "shortcut";
    /** Android's defaults (config_shortcut... and ShortcutService). */
    private static final int MAX_SHORTCUTS = 15;
    private static final int MAX_UPDATES_PER_INTERVAL = 10;
    private static final long RESET_INTERVAL_MS = 24 * 60 * 60 * 1000L;
    private static final int MAX_ICON_DIMENSION_DP = 48;

    private final Packages mPackages;
    private final Coverage mCoverage;
    /** Dynamic shortcuts by package, then by id, in the order they were set. */
    private final Map<String, Map<String, ShortcutInfo>> mShortcuts = new LinkedHashMap<>();

    public ShortcutService(Packages packages) {
        mPackages = packages;
        mCoverage = new Coverage(NAME, getClass(), IShortcutService.Stub.class);
    }

    public Coverage coverage() {
        return mCoverage;
    }

    /** {@code package-reset}: the package's dynamic shortcuts go. */
    public Map<String, Integer> forgetPackage(String packageName) {
        Map<String, ShortcutInfo> gone;
        synchronized (this) {
            gone = mShortcuts.remove(packageName);
        }
        return Map.of("shortcuts", gone != null ? gone.size() : 0);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    /** The calling uid must own {@code pkg}. */
    private void check(String pkg) {
        int uid = Binder.getCallingUid();
        if (uid != android.os.Process.SYSTEM_UID && mPackages.uid(pkg) != uid) {
            throw new SecurityException("calling uid " + uid + " is not " + pkg);
        }
    }

    private Map<String, ShortcutInfo> of(String pkg) {
        return mShortcuts.computeIfAbsent(pkg, k -> new LinkedHashMap<>());
    }

    @SuppressWarnings("unchecked")
    private static List<ShortcutInfo> list(ParceledListSlice slice) {
        return slice != null ? (List<ShortcutInfo>) slice.getList() : new ArrayList<>();
    }

    private synchronized boolean put(String pkg, List<ShortcutInfo> list, boolean replace) {
        Map<String, ShortcutInfo> m = of(pkg);
        int after = replace ? list.size() : m.size();
        if (!replace) {
            for (ShortcutInfo s : list) {
                if (!m.containsKey(s.getId())) {
                    after++;
                }
            }
        }
        if (after > MAX_SHORTCUTS) {
            throw new IllegalArgumentException("Max number of dynamic shortcuts exceeded");
        }
        if (replace) {
            m.clear();
        }
        for (ShortcutInfo s : list) {
            s.addFlags(ShortcutInfo.FLAG_DYNAMIC);
            m.put(s.getId(), s);
        }
        return true;
    }

    @Override
    public boolean setDynamicShortcuts(String packageName, ParceledListSlice shortcutInfoList,
            int userId) {
        check(packageName);
        return put(packageName, list(shortcutInfoList), true);
    }

    @Override
    public boolean addDynamicShortcuts(String packageName, ParceledListSlice shortcutInfoList,
            int userId) {
        check(packageName);
        return put(packageName, list(shortcutInfoList), false);
    }

    @Override
    public synchronized void pushDynamicShortcut(String packageName, ShortcutInfo shortcut,
            int userId) {
        check(packageName);
        Map<String, ShortcutInfo> m = of(packageName);
        if (!m.containsKey(shortcut.getId()) && m.size() >= MAX_SHORTCUTS) {
            // Android removes the lowest-ranked one to make room.
            String lowest = null;
            int rank = Integer.MIN_VALUE;
            for (ShortcutInfo s : m.values()) {
                if (s.getRank() >= rank) {
                    rank = s.getRank();
                    lowest = s.getId();
                }
            }
            m.remove(lowest);
        }
        shortcut.addFlags(ShortcutInfo.FLAG_DYNAMIC);
        m.put(shortcut.getId(), shortcut);
    }

    @Override
    public synchronized boolean updateShortcuts(String packageName, ParceledListSlice shortcuts,
            int userId) {
        check(packageName);
        Map<String, ShortcutInfo> m = of(packageName);
        for (ShortcutInfo s : list(shortcuts)) {
            ShortcutInfo old = m.get(s.getId());
            if (old != null) {
                old.copyNonNullFieldsFrom(s);
            }
        }
        return true;
    }

    @Override
    public synchronized void removeDynamicShortcuts(String packageName, List<String> shortcutIds,
            int userId) {
        check(packageName);
        Map<String, ShortcutInfo> m = of(packageName);
        for (String id : shortcutIds) {
            m.remove(id);
        }
    }

    @Override
    public synchronized void removeAllDynamicShortcuts(String packageName, int userId) {
        check(packageName);
        of(packageName).clear();
    }

    @Override
    public void removeLongLivedShortcuts(String packageName, List<String> shortcutIds,
            int userId) {
        removeDynamicShortcuts(packageName, shortcutIds, userId);
    }

    @Override
    public synchronized void disableShortcuts(String packageName, List<String> shortcutIds,
            CharSequence disabledMessage, int disabledMessageResId, int userId) {
        check(packageName);
        Map<String, ShortcutInfo> m = of(packageName);
        for (String id : shortcutIds) {
            // A disabled shortcut is removed from the dynamic ones.
            m.remove(id);
        }
    }

    @Override
    public void enableShortcuts(String packageName, List<String> shortcutIds, int userId) {
        check(packageName);
        // Only pinned and manifest shortcuts can be disabled and enabled;
        // there are none.
    }

    @Override
    public synchronized ParceledListSlice getShortcuts(String packageName, int matchFlags,
            int userId) {
        check(packageName);
        List<ShortcutInfo> out = new ArrayList<>();
        if ((matchFlags & ShortcutManager.FLAG_MATCH_DYNAMIC) != 0) {
            out.addAll(of(packageName).values());
        }
        return new ParceledListSlice<>(out);
    }

    @Override
    public int getMaxShortcutCountPerActivity(String packageName, int userId) {
        check(packageName);
        return MAX_SHORTCUTS;
    }

    @Override
    public int getRemainingCallCount(String packageName, int userId) {
        check(packageName);
        return MAX_UPDATES_PER_INTERVAL;
    }

    @Override
    public long getRateLimitResetTime(String packageName, int userId) {
        check(packageName);
        return SystemClock.elapsedRealtime() + RESET_INTERVAL_MS;
    }

    @Override
    public int getIconMaxDimensions(String packageName, int userId) {
        check(packageName);
        float density = Resources.getSystem().getDisplayMetrics().density;
        return (int) (MAX_ICON_DIMENSION_DP * (density > 0 ? density : 1f));
    }

    @Override
    public void reportShortcutUsed(String packageName, String shortcutId, int userId) {
        check(packageName);
        // Usage feeds the launcher's ranking; there is no launcher.
    }

    @Override
    public void onApplicationActive(String packageName, int userId) {
    }

    @Override
    public boolean isRequestPinItemSupported(String packageName, int user, int requestType) {
        // No launcher that can pin shortcuts or widgets.
        return false;
    }

    @Override
    public boolean requestPinShortcut(String packageName, ShortcutInfo shortcut,
            IntentSender resultIntent, int userId) {
        check(packageName);
        return false;
    }

    @Override
    public Intent createShortcutResultIntent(String packageName, ShortcutInfo shortcut,
            int userId) {
        check(packageName);
        return null;
    }
}
