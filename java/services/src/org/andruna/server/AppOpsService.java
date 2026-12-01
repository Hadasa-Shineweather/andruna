package org.andruna.server;

import android.app.AppOpsManager;
import android.app.SyncNotedAppOp;
import android.os.Parcel;
import android.os.RemoteException;

import com.android.internal.app.IAppOpsService;

import org.andruna.server.gen.UnsupportedIAppOpsService;

/**
 * {@code appops}: every operation has Android's default mode
 * ({@code AppOpsManager.opToDefaultMode}); no per-app modes are stored yet.
 * Notes are not recorded.
 *
 * <p>Implemented: checkOperation, noteOperation, checkPackage. Other
 * methods: Android's unsupported path.
 */
public final class AppOpsService extends UnsupportedIAppOpsService {
    public static final String NAME = "appops";
    private final Packages mPackages;
    private final Coverage mCoverage;

    public AppOpsService(Packages packages) {
        super(Permissions.Enforcer.INSTANCE);
        mPackages = packages;
        mCoverage = new Coverage(NAME, getClass(), IAppOpsService.Stub.class);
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

    private int mode(int code, int uid, String packageName) {
        if (packageName != null && mPackages.uid(packageName) != uid) {
            return AppOpsManager.MODE_ERRORED;
        }
        return AppOpsManager.opToDefaultMode(code);
    }

    @Override
    public int checkOperation(int code, int uid, String packageName) {
        return mode(code, uid, packageName);
    }

    @Override
    public SyncNotedAppOp noteOperation(int code, int uid, String packageName,
            String attributionTag, boolean shouldCollectAsyncNotedOp, String message,
            boolean shouldCollectMessage) {
        return new SyncNotedAppOp(mode(code, uid, packageName), code, attributionTag,
                packageName);
    }

    @Override
    public int checkPackage(int uid, String packageName) {
        return mPackages.uid(packageName) == uid ? AppOpsManager.MODE_ALLOWED
                : AppOpsManager.MODE_ERRORED;
    }
}
