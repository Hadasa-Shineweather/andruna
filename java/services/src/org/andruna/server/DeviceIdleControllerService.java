package org.andruna.server;

import android.os.IDeviceIdleController;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIDeviceIdleController;

/**
 * {@code deviceidle}: there is no doze and no app standby on Andruna (the
 * {@code power} service reports device idle off, ADR 0125), so no app is
 * ever restricted for battery: every app is answered as exempt from
 * battery optimizations ({@code PowerManager.isIgnoringBatteryOptimizations}
 * is true), and apps do not need to ask the user for the exemption.
 *
 * <p>Implemented: isPowerSaveWhitelistApp,
 * isPowerSaveWhitelistExceptIdleApp. Other methods: Android's unsupported
 * path.
 */
public final class DeviceIdleControllerService extends UnsupportedIDeviceIdleController {
    public static final String NAME = "deviceidle";

    private final Coverage mCoverage;

    public DeviceIdleControllerService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IDeviceIdleController.Stub.class);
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
    public boolean isPowerSaveWhitelistApp(String name) {
        return true;
    }

    @Override
    public boolean isPowerSaveWhitelistExceptIdleApp(String name) {
        return true;
    }
}
