package org.andruna.server;

import android.os.IThermalEventListener;
import android.os.IThermalService;
import android.os.IThermalStatusListener;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.Temperature;

import org.andruna.server.gen.UnsupportedIThermalService;

/**
 * {@code thermalservice}: a device without thermal sensors reported to
 * apps. Windows manages the PC's thermals itself; apps see no throttling
 * status ({@code THERMAL_STATUS_NONE}), no temperatures and no headroom
 * forecast (NaN, Android's answer when it is not supported). PowerManager
 * needs this service to exist.
 *
 * <p>Implemented: getCurrentThermalStatus,
 * getCurrentThermalStatusForDevice, getCurrentTemperatures,
 * getCurrentTemperaturesWithType, registerThermalStatusListener,
 * unregisterThermalStatusListener, registerThermalEventListener,
 * registerThermalEventListenerWithType, unregisterThermalEventListener,
 * getThermalHeadroom. Other methods: Android's unsupported path.
 */
public final class ThermalManagerService extends UnsupportedIThermalService {
    public static final String NAME = "thermalservice";

    private final Coverage mCoverage;

    public ThermalManagerService() {
        mCoverage = new Coverage(NAME, getClass(), IThermalService.Stub.class);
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
    public int getCurrentThermalStatus() {
        return Temperature.THROTTLING_NONE;
    }

    @Override
    public int getCurrentThermalStatusForDevice(int deviceId) {
        return Temperature.THROTTLING_NONE;
    }

    @Override
    public Temperature[] getCurrentTemperatures() {
        return new Temperature[0];
    }

    @Override
    public Temperature[] getCurrentTemperaturesWithType(int type) {
        return new Temperature[0];
    }

    @Override
    public boolean registerThermalStatusListener(IThermalStatusListener listener) {
        // Android calls the listener with the current status at once.
        try {
            listener.onStatusChange(Temperature.THROTTLING_NONE);
        } catch (RemoteException e) {
            return false;
        }
        return true;
    }

    @Override
    public boolean unregisterThermalStatusListener(IThermalStatusListener listener) {
        return true;
    }

    @Override
    public boolean registerThermalEventListener(IThermalEventListener listener) {
        return true;
    }

    @Override
    public boolean registerThermalEventListenerWithType(IThermalEventListener listener,
            int type) {
        return true;
    }

    @Override
    public boolean unregisterThermalEventListener(IThermalEventListener listener) {
        return true;
    }

    @Override
    public float getThermalHeadroom(int forecastSeconds) {
        return Float.NaN;
    }
}
