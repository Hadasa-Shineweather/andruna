package org.andruna.server;

import android.os.CoolingDevice;
import android.os.IThermalEventListener;
import android.os.IThermalHeadroomListener;
import android.os.IThermalService;
import android.os.IThermalStatusListener;
import android.os.Parcel;
import android.os.PowerManager;
import android.os.RemoteException;
import android.os.Temperature;

import org.andruna.server.gen.UnsupportedIThermalService;

/**
 * {@code thermalservice} (ADR 0121): Android's answers without a thermal HAL,
 * which PowerManager needs to exist. Andruna reads no PC temperatures: the
 * status is THERMAL_STATUS_NONE (what ThermalManagerService reports without
 * a HAL), there are no temperatures and no cooling devices, and the headroom
 * is unknown (NaN). Listeners are accepted; a status listener is told the
 * current status once, as on Android.
 *
 * <p>Other methods: Android's unsupported path ({@link Coverage}).
 */
public final class ThermalService extends UnsupportedIThermalService {
    public static final String NAME = "thermalservice";

    private final Coverage mCoverage;

    public ThermalService() {
        mCoverage = new Coverage(NAME, getClass(), IThermalService.Stub.class);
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
    public Temperature[] getCurrentTemperatures() {
        return new Temperature[0];
    }

    @Override
    public Temperature[] getCurrentTemperaturesWithType(int type) {
        return new Temperature[0];
    }

    @Override
    public boolean registerThermalStatusListener(IThermalStatusListener listener) {
        try {
            listener.onStatusChange(PowerManager.THERMAL_STATUS_NONE);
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
    public int getCurrentThermalStatus() {
        return PowerManager.THERMAL_STATUS_NONE;
    }

    @Override
    public CoolingDevice[] getCurrentCoolingDevices() {
        return new CoolingDevice[0];
    }

    @Override
    public CoolingDevice[] getCurrentCoolingDevicesWithType(int type) {
        return new CoolingDevice[0];
    }

    @Override
    public float getThermalHeadroom(int forecastSeconds) {
        return Float.NaN;
    }

    @Override
    public float[] getThermalHeadroomThresholds() {
        return new float[0];
    }

    @Override
    public boolean registerThermalHeadroomListener(IThermalHeadroomListener listener) {
        return true;
    }

    @Override
    public boolean unregisterThermalHeadroomListener(IThermalHeadroomListener listener) {
        return true;
    }
}
