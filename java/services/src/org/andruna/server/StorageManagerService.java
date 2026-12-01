package org.andruna.server;

import android.content.res.Resources;
import android.os.Binder;
import android.os.Environment;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.UserHandle;
import android.os.storage.IStorageManager;
import android.os.storage.StorageVolume;

import org.andruna.server.gen.UnsupportedIStorageManager;

import java.io.File;

/**
 * {@code mount}: storage volumes. Andruna has no shared storage for apps
 * yet (the user folders of 02-architecture.md are not mapped into app
 * processes), so the volume list is what Android's StorageManagerService
 * answers when no primary storage is defined: one emulated primary volume
 * at the legacy external storage path in state {@code removed}. Apps see
 * {@code Environment.getExternalStorageState()} as "removed" and keep
 * their files in their own data directory.
 *
 * <p>Implemented: getVolumeList. Other methods: Android's unsupported path.
 */
public final class StorageManagerService extends UnsupportedIStorageManager {
    public static final String NAME = "mount";
    private final Packages mPackages;
    private final Coverage mCoverage;

    public StorageManagerService(Packages packages) {
        super(Permissions.Enforcer.INSTANCE);
        mPackages = packages;
        mCoverage = new Coverage(NAME, getClass(), IStorageManager.Stub.class);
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
    public StorageVolume[] getVolumeList(int userId, String callingPackage, int flags) {
        int uid = Binder.getCallingUid();
        if (callingPackage != null && uid != android.os.Process.SYSTEM_UID
                && mPackages.uid(callingPackage) != uid) {
            throw new SecurityException("callingPackage does not match UID");
        }
        // Environment.getLegacyExternalStorageDirectory reads
        // EXTERNAL_STORAGE, which Android's init sets to /sdcard; the
        // system server's environment does not have it.
        String legacy = System.getenv("EXTERNAL_STORAGE");
        File path = new File(legacy != null ? legacy : "/sdcard");
        String description = Resources.getSystem().getString(android.R.string.unknownName);
        return new StorageVolume[] {
            new StorageVolume("stub_primary", path, path, description, true /* primary */,
                    false /* removable */, true /* emulated */, false /* externallyManaged */,
                    false /* allowMassStorage */, 0L /* maxFileSize */, new UserHandle(userId),
                    null /* uuid */, null /* fsUuid */, Environment.MEDIA_REMOVED)
        };
    }
}
