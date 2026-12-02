package org.andruna.server;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.IBluetoothManager;
import android.bluetooth.IBluetoothManagerCallback;
import android.content.AttributionSource;
import android.content.Intent;
import android.os.IBinder;
import android.os.IpcDataCache;
import android.os.Parcel;
import android.os.RemoteCallbackList;
import android.os.RemoteException;
import android.util.Slog;

import org.andruna.server.gen.UnsupportedIBluetoothManager;

import java.util.function.Consumer;

/**
 * {@code bluetooth_manager} (ADR 0135): the PC's Bluetooth radio, through
 * sysd. Registered only when the PC has a radio; without one the framework
 * answers as on a device without Bluetooth (ADR 0131).
 *
 * <p>The adapter is on or off as Windows' radio is, and follows it
 * ({@code ACTION_STATE_CHANGED}, the managers' callbacks). Its name is the
 * PC's, which other devices see; its address is hidden, as Android hides it
 * from apps ({@code 02:00:00:00:00:00}). Apps cannot turn the PC's radio on
 * or off: {@code enable} and {@code disable} return false, as Android's do
 * for apps targeting API 33 and later (Windows' settings turn it on).
 */
public final class BluetoothManagerService extends UnsupportedIBluetoothManager {
    public static final String NAME = "bluetooth_manager";
    private static final String TAG = "AndrunaBluetooth";

    private final BluetoothRadio mRadio;
    private final BluetoothAdapterService mAdapter;
    private final Coverage mCoverage;
    private final RemoteCallbackList<IBluetoothManagerCallback> mCallbacks =
            new RemoteCallbackList<>();
    private volatile Consumer<Intent> mBroadcaster;
    private volatile int mLastState;

    public BluetoothManagerService(BluetoothRadio radio, BluetoothAdapterService adapter) {
        mRadio = radio;
        mAdapter = adapter;
        mCoverage = new Coverage(NAME, getClass(), IBluetoothManager.Stub.class);
        mLastState = getState();
        radio.addListener(this::onEvent);
    }

    public Coverage coverage() {
        return mCoverage;
    }

    /** Sends the adapter's state broadcasts. */
    void setBroadcaster(Consumer<Intent> b) {
        mBroadcaster = b;
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    private void onEvent(BluetoothWire.Event e) {
        if (e.kind != BluetoothWire.EV_ADAPTER) {
            return;
        }
        int now = getState();
        int before = mLastState;
        if (now == before) {
            return;
        }
        mLastState = now;
        Slog.i(TAG, "adapter " + BluetoothAdapter.nameForState(before) + " -> "
                + BluetoothAdapter.nameForState(now));
        // The framework caches the state (IpcDataCache): a change is told.
        IpcDataCache.invalidateCache(IBluetoothManager.IPC_CACHE_MODULE_SYSTEM,
                IBluetoothManager.GET_SYSTEM_STATE_API);
        int n = mCallbacks.beginBroadcast();
        try {
            for (int i = 0; i < n; i++) {
                try {
                    if (now == BluetoothAdapter.STATE_ON) {
                        mCallbacks.getBroadcastItem(i).onBluetoothOn();
                    } else {
                        mCallbacks.getBroadcastItem(i).onBluetoothOff();
                    }
                } catch (RemoteException ignored) {
                    // The app is gone.
                }
            }
        } finally {
            mCallbacks.finishBroadcast();
        }
        Consumer<Intent> b = mBroadcaster;
        if (b != null) {
            Intent i = new Intent(BluetoothAdapter.ACTION_STATE_CHANGED);
            i.putExtra(BluetoothAdapter.EXTRA_PREVIOUS_STATE, before);
            i.putExtra(BluetoothAdapter.EXTRA_STATE, now);
            b.accept(i);
        }
    }

    @Override
    public IBinder registerAdapter(IBluetoothManagerCallback callback) {
        if (callback != null) {
            mCallbacks.register(callback);
        }
        return mAdapter;
    }

    @Override
    public void unregisterAdapter(IBluetoothManagerCallback callback) {
        if (callback != null) {
            mCallbacks.unregister(callback);
        }
    }

    @Override
    public int getState() {
        return mRadio.on() ? BluetoothAdapter.STATE_ON : BluetoothAdapter.STATE_OFF;
    }

    @Override
    public String getAddress(AttributionSource source) {
        mRadio.enforceConnect("getAddress");
        // Android gives apps no adapter address (LOCAL_MAC_ADDRESS is a
        // system permission).
        return IBluetoothManager.DEFAULT_MAC_ADDRESS;
    }

    @Override
    public String getName(AttributionSource source) {
        mRadio.enforceConnect("getName");
        return mRadio.name();
    }

    @Override
    public void setName(String name, AttributionSource source) {
        // The PC's name is Windows'.
        mRadio.enforceConnect("setName");
    }

    @Override
    public boolean isBleScanAvailable() {
        // "Scanning always available" while Bluetooth is off: no.
        return false;
    }

    @Override
    public boolean enable(AttributionSource source) {
        mRadio.enforceConnect("enable");
        return false;
    }

    @Override
    public boolean enableNoAutoConnect(AttributionSource source) {
        mRadio.enforceConnect("enableNoAutoConnect");
        return false;
    }

    @Override
    public boolean disable(AttributionSource source, boolean persist) {
        mRadio.enforceConnect("disable");
        return false;
    }

    @Override
    public boolean enableBle(AttributionSource source, IBinder b) {
        return false;
    }

    @Override
    public boolean disableBle(AttributionSource source, IBinder b) {
        return false;
    }

    @Override
    public boolean isAutoOnSupported() {
        return false;
    }
}
