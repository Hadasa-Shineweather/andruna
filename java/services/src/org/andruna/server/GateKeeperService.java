package org.andruna.server;

import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;

/**
 * {@code android.service.gatekeeper.IGateKeeperService} (ADR 0169): the
 * user's secure id, which the framework's keystore client binds keys
 * requiring user authentication to (GateKeeper.getSecureUserId). It is
 * sysd's keystore's, and only while Windows Hello can verify the user;
 * otherwise 0, as Android's gatekeeper answers without a lock screen
 * credential (key generation then fails with "Secure lock screen must be
 * enabled").
 *
 * <p>Andruna has no Android credential: enroll, verify and verifyChallenge
 * (the lock screen's) are not answered (UNKNOWN_TRANSACTION), nor are
 * clearSecureUserId and reportDeviceSetupComplete.
 *
 * <p>A plain Binder that reads the parcels: the transaction codes are the
 * AIDL's order (system/core gatekeeperd/binder), as IGateKeeperService's
 * generated stub is compiled into framework.jar only from ADR 0169 on.
 */
public final class GateKeeperService extends Binder {
    public static final String NAME = "android.service.gatekeeper.IGateKeeperService";
    static final String DESCRIPTOR = "android.service.gatekeeper.IGateKeeperService";
    /** getSecureUserId(int userId): the fourth method. */
    static final int TRANSACTION_GET_SECURE_USER_ID = FIRST_CALL_TRANSACTION + 3;

    private final WindowsHello mHello;

    public GateKeeperService(WindowsHello hello) {
        mHello = hello;
        attachInterface(null, DESCRIPTOR);
    }

    @Override
    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (code != TRANSACTION_GET_SECURE_USER_ID) {
            return super.onTransact(code, data, reply, flags);
        }
        data.enforceInterface(DESCRIPTOR);
        data.readInt(); // userId: Andruna has one user
        long sid = mHello.secureUserId();
        if (reply != null) {
            reply.writeNoException();
            reply.writeLong(sid);
        }
        return true;
    }
}
