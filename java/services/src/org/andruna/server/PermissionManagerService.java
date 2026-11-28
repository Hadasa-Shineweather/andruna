package org.andruna.server;

import android.os.Parcel;
import android.os.RemoteException;
import android.permission.IPermissionManager;

import org.andruna.server.gen.UnsupportedIPermissionManager;

/**
 * {@code permissionmgr}: permission checks ({@link Permissions}).
 *
 * <p>Implemented: checkPermission, checkUidPermission. Other methods
 * (grants, flags, listeners): Android's unsupported path.
 */
public final class PermissionManagerService extends UnsupportedIPermissionManager {
    public static final String NAME = "permissionmgr";
    private final Packages mPackages;
    private final Coverage mCoverage;

    public PermissionManagerService(Packages packages) {
        super(Permissions.Enforcer.INSTANCE);
        mPackages = packages;
        mCoverage = new Coverage(NAME, getClass(), IPermissionManager.Stub.class);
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
    public int checkPermission(String packageName, String permissionName,
            String persistentDeviceId, int userId) {
        int uid = mPackages.uid(packageName);
        return uid < 0 ? android.content.pm.PackageManager.PERMISSION_DENIED
                : Permissions.check(permissionName, uid);
    }

    @Override
    public int checkUidPermission(int uid, String permissionName, int deviceId) {
        return Permissions.check(permissionName, uid);
    }
}
