package org.andruna.server;

import android.os.CombinedVibration;
import android.os.IBinder;
import android.os.IVibratorManagerService;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.VibrationAttributes;
import android.os.VibratorInfo;

import org.andruna.server.gen.UnsupportedIVibratorManagerService;

/**
 * {@code vibrator_manager} (ADR 0139): a device without a vibrator. There
 * are no vibrator ids, no capabilities and no vibrator info, so
 * {@code Vibrator.hasVibrator()} is false; vibrations and haptic feedback
 * are accepted and do nothing, as on a device without a vibrator.
 *
 * <p>Implemented: getVibratorIds, getCapabilities, getVibratorInfo,
 * isVibrating, setAlwaysOnEffect, vibrate, cancelVibrate,
 * performHapticFeedback, performHapticFeedbackForInputDevice. Other
 * methods: Android's unsupported path.
 */
public final class VibratorManagerService extends UnsupportedIVibratorManagerService {
    public static final String NAME = "vibrator_manager";

    private final Coverage mCoverage;

    public VibratorManagerService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IVibratorManagerService.Stub.class);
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
    public int[] getVibratorIds() {
        return new int[0];
    }

    @Override
    public int getCapabilities() {
        return 0;
    }

    @Override
    public VibratorInfo getVibratorInfo(int vibratorId) {
        return null;
    }

    @Override
    public boolean isVibrating(int vibratorId) {
        return false;
    }

    @Override
    public boolean setAlwaysOnEffect(int uid, String opPkg, int alwaysOnId,
            CombinedVibration vibration, VibrationAttributes attributes) {
        return false;
    }

    @Override
    public void vibrate(int uid, int deviceId, String opPkg, CombinedVibration vibration,
            VibrationAttributes attributes, String reason, IBinder token) {
        // No vibrator.
    }

    @Override
    public void cancelVibrate(int usageFilter, IBinder token) {
    }

    @Override
    public void performHapticFeedback(int uid, int deviceId, String opPkg, int constant,
            int usage, String reason, int flags, int privFlags) {
    }

    @Override
    public void performHapticFeedbackForInputDevice(int uid, int deviceId, String opPkg,
            int constant, int inputDeviceId, int inputSource, String reason, int flags,
            int privFlags) {
    }
}
