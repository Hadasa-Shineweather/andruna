package org.andruna.server;

import android.os.Binder;
import android.os.IBinder;
import android.os.IPowerManager;
import android.os.IWakeLockCallback;
import android.os.Parcel;
import android.os.PowerManager;
import android.os.PowerSaveState;
import android.os.Process;
import android.os.RemoteException;
import android.os.WorkSource;
import android.util.Slog;

import org.andruna.server.gen.UnsupportedIPowerManager;

import java.util.HashMap;
import java.util.Map;

/**
 * {@code power} (ADR 0123): the PC's power as Windows reports it, and the
 * apps' wake locks, which keep the PC awake while they are held.
 *
 * <ul>
 *   <li>Wake locks: accepted from apps that hold WAKE_LOCK (SecurityException
 *       otherwise, as on Android), tracked per token until released or the
 *       holder dies. While a partial wake lock is held sysd keeps the PC from
 *       sleeping; while a screen or full wake lock is held it also keeps the
 *       display on ({@code @andruna awake}, SetThreadExecutionState). The
 *       proximity, doze and draw levels are not supported (no proximity
 *       sensor, no doze); isWakeLockLevelSupported says so.
 *   <li>The device is interactive (a PC is in use while Andruna runs; when
 *       Windows sleeps, so does every app). No device idle (doze) modes.
 *   <li>Power save: Windows' battery saver (energy saver), from sysd's
 *       {@code power} line at the system server's start. Battery saver is
 *       supported when the PC has a battery. Its state is not changed from
 *       here (Windows owns it).
 *   <li>Sustained performance mode: not supported (framework-res says so).
 * </ul>
 *
 * <p>Other methods: Android's unsupported path ({@link Coverage}).
 */
public final class PowerManagerService extends UnsupportedIPowerManager {
    public static final String NAME = "power";
    private static final String TAG = "AndrunaPower";

    private final Control mControl;
    private final Coverage mCoverage;

    private static final class Lock implements IBinder.DeathRecipient {
        final IBinder token;
        final int level;
        final String tag;
        final String packageName;
        final int uid;

        Lock(IBinder token, int level, String tag, String packageName, int uid) {
            this.token = token;
            this.level = level;
            this.tag = tag;
            this.packageName = packageName;
            this.uid = uid;
        }

        PowerManagerService owner;

        @Override
        public void binderDied() {
            owner.remove(token);
        }
    }

    private final Map<IBinder, Lock> mLocks = new HashMap<>();
    private String mAwake = "none";

    public PowerManagerService(Control control) {
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), IPowerManager.Stub.class);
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

    // ---- wake locks

    /** The levels Andruna supports: partial, screen dim, screen bright, full. */
    static boolean supported(int level) {
        switch (level) {
            case PowerManager.PARTIAL_WAKE_LOCK:
            case PowerManager.SCREEN_DIM_WAKE_LOCK:
            case PowerManager.SCREEN_BRIGHT_WAKE_LOCK:
            case PowerManager.FULL_WAKE_LOCK:
                return true;
            default:
                return false;
        }
    }

    /** What the held locks ask of the PC: none, system or display. */
    static String awakeFor(Iterable<Integer> levels) {
        String r = "none";
        for (int level : levels) {
            if (level == PowerManager.PARTIAL_WAKE_LOCK) {
                if (r.equals("none")) {
                    r = "system";
                }
            } else if (supported(level)) {
                return "display";
            }
        }
        return r;
    }

    private void acquire(IBinder token, int flags, String tag, String packageName, int uid) {
        if (token == null) {
            throw new IllegalArgumentException("lock must not be null");
        }
        int callingUid = Binder.getCallingUid();
        if (callingUid != Process.SYSTEM_UID && Permissions.check(
                android.Manifest.permission.WAKE_LOCK, callingUid)
                        != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            throw new SecurityException("Neither user " + callingUid
                    + " nor current process has android.permission.WAKE_LOCK.");
        }
        int level = flags & PowerManager.WAKE_LOCK_LEVEL_MASK;
        Lock l = new Lock(token, level, tag, packageName, uid);
        l.owner = this;
        synchronized (this) {
            Lock old = mLocks.put(token, l);
            if (old != null) {
                token.unlinkToDeath(old, 0);
            }
            try {
                token.linkToDeath(l, 0);
            } catch (RemoteException e) {
                // The holder is already gone.
                mLocks.remove(token);
            }
            update();
        }
    }

    void remove(IBinder token) {
        synchronized (this) {
            Lock l = mLocks.remove(token);
            if (l != null) {
                token.unlinkToDeath(l, 0);
                update();
            }
        }
    }

    /** Reports the strongest held level to sysd when it changed. */
    private void update() {
        java.util.List<Integer> levels = new java.util.ArrayList<>();
        for (Lock l : mLocks.values()) {
            levels.add(l.level);
        }
        String a = awakeFor(levels);
        if (!a.equals(mAwake)) {
            mAwake = a;
            Slog.i(TAG, "wake locks: " + mLocks.size() + " held, keep awake: " + a);
            Control.reply("awake " + a);
        }
    }

    /** Held wake locks (tests and dumps). */
    public synchronized int heldLocks() {
        return mLocks.size();
    }

    @Override
    public void acquireWakeLock(IBinder lock, int flags, String tag, String packageName,
            WorkSource ws, String historyTag, int displayId, IWakeLockCallback callback) {
        acquire(lock, flags, tag, packageName, Binder.getCallingUid());
    }

    @Override
    public void acquireWakeLockWithUid(IBinder lock, int flags, String tag, String packageName,
            int uidtoblame, int displayId, IWakeLockCallback callback) {
        acquire(lock, flags, tag, packageName, uidtoblame);
    }

    @Override
    public void releaseWakeLock(IBinder lock, int flags) {
        remove(lock);
    }

    @Override
    public void releaseWakeLockAsync(IBinder lock, int flags) {
        remove(lock);
    }

    @Override
    public void updateWakeLockUids(IBinder lock, int[] uids) {
        // Attribution only; the lock stays held.
    }

    @Override
    public void updateWakeLockUidsAsync(IBinder lock, int[] uids) {
    }

    @Override
    public void updateWakeLockWorkSource(IBinder lock, WorkSource ws, String historyTag) {
    }

    @Override
    public void updateWakeLockCallback(IBinder lock, IWakeLockCallback callback) {
    }

    @Override
    public boolean isWakeLockLevelSupported(int level) {
        return supported(level);
    }

    @Override
    public boolean isWakeLockLevelSupportedWithDisplayId(int level, int displayId) {
        return supported(level);
    }

    // ---- state

    @Override
    public void userActivity(int displayId, long time, int event, int flags) {
        // Windows tracks the user's activity itself.
    }

    @Override
    public boolean isInteractive() {
        return true;
    }

    @Override
    public boolean isDisplayInteractive(int displayId) {
        return true;
    }

    private Control.PowerSpec power() {
        return mControl.power();
    }

    @Override
    public boolean isPowerSaveMode() {
        Control.PowerSpec p = power();
        return p != null && p.saver;
    }

    @Override
    public PowerSaveState getPowerSaveState(int serviceType) {
        boolean saver = isPowerSaveMode();
        return new PowerSaveState.Builder()
                .setBatterySaverEnabled(saver)
                .setGlobalBatterySaverEnabled(saver)
                .setBrightnessFactor(1f)
                .build();
    }

    @Override
    public boolean isBatterySaverSupported() {
        Control.PowerSpec p = power();
        return p != null && p.batteryPercent >= 0;
    }

    @Override
    public boolean areAutoPowerSaveModesEnabled() {
        return false;
    }

    @Override
    public boolean isDeviceIdleMode() {
        return false;
    }

    @Override
    public boolean isLightDeviceIdleMode() {
        return false;
    }

    @Override
    public boolean isLowPowerStandbySupported() {
        return false;
    }

    @Override
    public boolean isLowPowerStandbyEnabled() {
        return false;
    }

    /** Low power standby is off: every app, reason and feature is allowed. */
    @Override
    public boolean isExemptFromLowPowerStandby() {
        return true;
    }

    @Override
    public boolean isReasonAllowedInLowPowerStandby(int reason) {
        return true;
    }

    @Override
    public boolean isFeatureAllowedInLowPowerStandby(String feature) {
        return true;
    }

    @Override
    public boolean isScreenBrightnessBoosted() {
        return false;
    }

    @Override
    public boolean isAmbientDisplayAvailable() {
        return false;
    }

    @Override
    public int getLastShutdownReason() {
        return PowerManager.SHUTDOWN_REASON_UNKNOWN;
    }
}
