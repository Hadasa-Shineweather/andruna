package org.andruna.server;

import android.os.IBinder;
import android.os.IPowerManager;
import android.os.IWakeLockCallback;
import android.os.Parcel;
import android.os.PowerManager;
import android.os.PowerSaveState;
import android.os.RemoteException;
import android.os.WorkSource;

import org.andruna.server.gen.UnsupportedIPowerManager;

import java.util.HashMap;
import java.util.Map;

/**
 * {@code power}: the power state of a PC that is in use. The display is on
 * and interactive while an app runs (it has a window on the desktop),
 * battery saver and device idle (doze) are off, low-power standby is not
 * supported. Wake locks are accepted and kept per binder, as Android
 * does, but they do not keep Windows from sleeping yet: when Windows
 * sleeps, apps are suspended with it (docs/plan/quality-debt.md, ADR
 * 0125). Apps cannot turn the screen on or off.
 *
 * <p>Implemented: acquireWakeLock, acquireWakeLockWithUid,
 * releaseWakeLock, updateWakeLockUids, updateWakeLockWorkSource,
 * isWakeLockLevelSupported, isInteractive, isDisplayInteractive,
 * isPowerSaveMode, getPowerSaveState, isDeviceIdleMode,
 * isLightDeviceIdleMode, isLowPowerStandbySupported,
 * isLowPowerStandbyEnabled, isExemptFromLowPowerStandby,
 * isReasonAllowedInLowPowerStandby, isFeatureAllowedInLowPowerStandby,
 * isAmbientDisplayAvailable, isScreenBrightnessBoosted, userActivity.
 * Other methods: Android's unsupported path.
 */
public final class PowerManagerService extends UnsupportedIPowerManager {
    public static final String NAME = "power";

    private final Coverage mCoverage;
    /** Held wake locks: binder to tag. */
    private final Map<IBinder, String> mWakeLocks = new HashMap<>();

    public PowerManagerService() {
        mCoverage = new Coverage(NAME, getClass(), IPowerManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    private void hold(IBinder lock, String tag) {
        if (lock == null) {
            throw new IllegalArgumentException("lock must not be null");
        }
        synchronized (mWakeLocks) {
            mWakeLocks.put(lock, tag);
        }
    }

    @Override
    public void acquireWakeLock(IBinder lock, int flags, String tag, String packageName,
            WorkSource ws, String historyTag, int displayId, IWakeLockCallback callback) {
        hold(lock, tag);
    }

    @Override
    public void acquireWakeLockWithUid(IBinder lock, int flags, String tag, String packageName,
            int uidtoblame, int displayId, IWakeLockCallback callback) {
        hold(lock, tag);
    }

    @Override
    public void releaseWakeLock(IBinder lock, int flags) {
        synchronized (mWakeLocks) {
            mWakeLocks.remove(lock);
        }
    }

    @Override
    public void updateWakeLockUids(IBinder lock, int[] uids) {
    }

    @Override
    public void updateWakeLockWorkSource(IBinder lock, WorkSource ws, String historyTag) {
    }

    @Override
    public boolean isWakeLockLevelSupported(int level) {
        // Android supports the partial and the screen levels on a device
        // with a screen; proximity needs a proximity sensor.
        return level != PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK;
    }

    @Override
    public void userActivity(int displayId, long time, int event, int flags) {
    }

    @Override
    public boolean isInteractive() {
        return true;
    }

    @Override
    public boolean isDisplayInteractive(int displayId) {
        return true;
    }

    @Override
    public boolean isPowerSaveMode() {
        return false;
    }

    @Override
    public PowerSaveState getPowerSaveState(int serviceType) {
        return new PowerSaveState.Builder()
                .setBatterySaverEnabled(false)
                .setGlobalBatterySaverEnabled(false)
                .setBrightnessFactor(1f)
                .build();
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
    public boolean isAmbientDisplayAvailable() {
        return false;
    }

    @Override
    public boolean isScreenBrightnessBoosted() {
        return false;
    }
}
