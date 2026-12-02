package org.andruna.server;

import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;

import com.android.internal.statusbar.IStatusBarService;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.HashMap;
import java.util.Map;

/**
 * {@code statusbar}: the status bar service of a device whose system UI
 * has no quick settings panel (ADR 0130). An app's TileService asks to be
 * bound when its tile changes (requestTileServiceListeningState); with no
 * panel no tile is shown, so the request changes nothing, as on a device
 * whose panel does not show that tile.
 *
 * <p>Implemented: requestTileServiceListeningState. Other methods:
 * Android's unsupported path ({@link Coverage}).
 *
 * <p>Like {@link AudioService}, a plain Binder that reads the parcels of
 * the generated proxy: the generated AIDL sources of IStatusBarService are
 * not among those the unsupported bases are made from.
 */
public final class StatusBarService extends Binder {
    public static final String NAME = "statusbar";
    static final String DESCRIPTOR = "com.android.internal.statusbar.IStatusBarService";

    private final Coverage mCoverage;
    private final Map<Integer, String> mNames = new HashMap<>();

    public StatusBarService() {
        attachInterface(null, DESCRIPTOR);
        mCoverage = new Coverage(NAME, getClass(), IStatusBarService.Stub.class);
        for (Field f : IStatusBarService.Stub.class.getDeclaredFields()) {
            if (f.getName().startsWith("TRANSACTION_") && f.getType() == int.class
                    && Modifier.isStatic(f.getModifiers())) {
                try {
                    f.setAccessible(true);
                    mNames.put(f.getInt(null), f.getName().substring("TRANSACTION_".length()));
                } catch (IllegalAccessException e) {
                    throw new IllegalStateException(e);
                }
            }
        }
    }

    public Coverage coverage() {
        return mCoverage;
    }

    @Override
    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (code < FIRST_CALL_TRANSACTION || code > LAST_CALL_TRANSACTION) {
            return super.onTransact(code, data, reply, flags);
        }
        if (mCoverage.unsupported(code)) {
            return false;
        }
        data.enforceInterface(DESCRIPTOR);
        if ("requestTileServiceListeningState".equals(mNames.get(code))) {
            requestTileServiceListeningState(data, reply);
            return true;
        }
        return false;
    }

    /** No quick settings panel shows the tile: nothing to bind. */
    public void requestTileServiceListeningState(Parcel data, Parcel reply) {
        if (reply != null) {
            reply.writeNoException();
        }
    }
}
