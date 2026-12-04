package org.andruna.server;

import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;

import android.app.trust.ITrustManager;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.HashMap;
import java.util.Map;

/**
 * {@code trust}: the trust service of a device without an Android lock
 * screen (ADR 0137), which KeyguardManager needs to exist. Windows locks
 * the PC, and an app that runs is used by the signed-in user, so:
 *
 * <ul>
 *   <li>isDeviceSecure: whether Windows Hello can verify the user (a
 *       Windows Hello PIN is set up), the device credential of ADR 0169
 *   <li>isDeviceLocked: false (an app's window is on the user's desktop)
 *   <li>isTrustUsuallyManaged, isActiveUnlockRunning, isInSignificantPlace:
 *       false (no trust agents)
 *   <li>trust and device-locked listeners: accepted, never called (the
 *       state does not change)
 * </ul>
 *
 * <p>Other methods (the lock screen's own reports): Android's unsupported
 * path ({@link Coverage}).
 *
 * <p>A plain Binder that reads the parcels of the generated proxy, like
 * {@link AudioService}: ITrustManager's generated sources are not among
 * those the unsupported bases are made from.
 */
public final class TrustService extends Binder {
    public static final String NAME = "trust";
    static final String DESCRIPTOR = "android.app.trust.ITrustManager";

    private final Coverage mCoverage;
    private final Map<Integer, String> mNames = new HashMap<>();
    private final WindowsHello mHello;

    public TrustService(WindowsHello hello) {
        mHello = hello;
        attachInterface(null, DESCRIPTOR);
        mCoverage = new Coverage(NAME, getClass(), ITrustManager.Stub.class);
        for (Field f : ITrustManager.Stub.class.getDeclaredFields()) {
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
        switch (mNames.get(code)) {
            case "isDeviceSecure": isDeviceSecure(data, reply); break;
            case "isDeviceLocked": isDeviceLocked(data, reply); break;
            case "isTrustUsuallyManaged": isTrustUsuallyManaged(data, reply); break;
            case "isActiveUnlockRunning": isActiveUnlockRunning(data, reply); break;
            case "isInSignificantPlace": isInSignificantPlace(data, reply); break;
            case "registerTrustListener": registerTrustListener(data, reply); break;
            case "unregisterTrustListener": unregisterTrustListener(data, reply); break;
            case "registerDeviceLockedStateListener":
                registerDeviceLockedStateListener(data, reply);
                break;
            case "unregisterDeviceLockedStateListener":
                unregisterDeviceLockedStateListener(data, reply);
                break;
            default: return false;
        }
        return true;
    }

    private static void answer(Parcel reply, boolean value) {
        if (reply != null) {
            reply.writeNoException();
            reply.writeBoolean(value);
        }
    }

    private static void done(Parcel reply) {
        if (reply != null) {
            reply.writeNoException();
        }
    }

    public void isDeviceSecure(Parcel data, Parcel reply) {
        answer(reply, mHello.secure());
    }

    public void isDeviceLocked(Parcel data, Parcel reply) {
        answer(reply, false);
    }

    public void isTrustUsuallyManaged(Parcel data, Parcel reply) {
        answer(reply, false);
    }

    public void isActiveUnlockRunning(Parcel data, Parcel reply) {
        answer(reply, false);
    }

    public void isInSignificantPlace(Parcel data, Parcel reply) {
        answer(reply, false);
    }

    public void registerTrustListener(Parcel data, Parcel reply) {
        done(reply);
    }

    public void unregisterTrustListener(Parcel data, Parcel reply) {
        done(reply);
    }

    public void registerDeviceLockedStateListener(Parcel data, Parcel reply) {
        done(reply);
    }

    public void unregisterDeviceLockedStateListener(Parcel data, Parcel reply) {
        done(reply);
    }
}
