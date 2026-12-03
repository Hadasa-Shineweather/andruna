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

import android.util.Slog;

import java.io.File;
import java.io.IOException;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * {@code mount}: storage volumes. One emulated primary volume ("Internal
 * shared storage") at the legacy external storage path, {@code mounted}
 * (ADR 0143). Each app's process sees that path in its own data: Andruna
 * makes it, with Android's standard directories (Download, Pictures and
 * the others), when the app's process starts (andruna-app's
 * {@code framework::prepare}). What an app keeps there is its own: other
 * apps and Windows do not see it until the user folders of
 * 02-architecture.md (D-19) are mapped.
 *
 * <p>The cache quota of an app is Android's default: StorageStatsService
 * answers {@code DEFAULT_QUOTA} (64 MiB) until its cache quota strategy
 * has computed quotas from usage statistics, which Andruna does not keep.
 * Apps size their caches with it (coil's disk cache, for one, refuses 0).
 *
 * <p>An app's own directories under the volume's path
 * ({@code Android/data/<package>} and the like) are made by the app's
 * process itself, in its own data ({@code getExternalFilesDir} creates
 * them). It asks {@code mkdirs} only when it cannot; the system server
 * cannot make a directory in an app's data either, so that is refused the
 * way Android refuses a directory vold could not prepare:
 * {@code IllegalStateException} ("Failed to prepare"), and the app gets
 * null for that directory.
 *
 * <p>Implemented: getVolumeList, getCacheQuotaBytes, mkdirs, fixupAppDir.
 * Other methods: Android's unsupported path.
 */
public final class StorageManagerService extends UnsupportedIStorageManager {
    public static final String NAME = "mount";
    private final Packages mPackages;
    private final Coverage mCoverage;

    /** StorageStatsService.DEFAULT_QUOTA. */
    static final long DEFAULT_CACHE_QUOTA = 64L * 1024 * 1024;

    private static final String TAG = "AndrunaStorage";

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
    public long getCacheQuotaBytes(String volumeUuid, int uid) {
        // Another app's quota needs STORAGE_INTERNAL, as on Android.
        if (uid != Binder.getCallingUid()) {
            throw new SecurityException("getCacheQuotaBytes of uid " + uid
                    + " needs android.permission.STORAGE_INTERNAL");
        }
        return DEFAULT_CACHE_QUOTA;
    }

    /** The legacy external storage path, the primary volume's path. */
    private static String volumeRoot() {
        // Environment.getLegacyExternalStorageDirectory reads
        // EXTERNAL_STORAGE, which Android's init sets to /sdcard; the
        // system server's environment does not have it.
        String legacy = System.getenv("EXTERNAL_STORAGE");
        return legacy != null ? legacy : "/sdcard";
    }

    /**
     * StorageManagerService.KNOWN_APP_DIR_PATHS, also under the primary
     * volume's own path: group 1 the user id (or none), group 2 the package.
     */
    static Pattern appDirPaths() {
        return Pattern.compile("(?i)^(?:/storage/[^/]+/(?:([0-9]+)/)?|"
                + Pattern.quote(volumeRoot()) + "/)Android/(?:data|media|obb|sandbox)/([^/]+)(/.*)?");
    }

    /**
     * The app's own directory on shared storage, as Android checks it (a
     * known app directory of the calling package and user). The app could
     * not make it in its own data, and the system server cannot either
     * (the volume's path is in the app's own data), so this throws
     * {@code IllegalStateException} as Android does when vold cannot
     * prepare it.
     */
    @Override
    public void mkdirs(String callingPkg, String appPath) {
        int uid = Binder.getCallingUid();
        int userId = UserHandle.getUserId(uid);
        if (callingPkg == null || mPackages.uid(callingPkg) != uid) {
            throw new SecurityException("callingPackage does not match UID");
        }
        File appFile;
        try {
            appFile = new File(appPath).getCanonicalFile();
        } catch (IOException e) {
            throw new IllegalStateException("Failed to resolve " + appPath + ": " + e);
        }
        String path = appFile.getAbsolutePath();
        if (!path.endsWith("/")) {
            path = path + "/";
        }
        Matcher m = appDirPaths().matcher(path);
        if (!m.matches()) {
            throw new SecurityException("Invalid mkdirs path: " + appFile
                    + " is not a known app path.");
        }
        if (!m.group(2).equals(callingPkg)) {
            throw new SecurityException("Invalid mkdirs path: " + appFile
                    + " does not contain calling package " + callingPkg);
        }
        if (m.group(1) != null && !m.group(1).equals(Integer.toString(userId))) {
            throw new SecurityException("Invalid mkdirs path: " + appFile
                    + " does not match calling user id " + userId);
        }
        throw new IllegalStateException("Failed to prepare " + path
                + ": the app's storage is in its own process");
    }

    /**
     * Android asks vold to repair the owner and modes of an app's directory
     * on shared storage. The app's shared storage is in its own data, owned
     * by it, and there is no vold: nothing to repair; a path that is not an
     * app directory is logged, as Android.
     */
    @Override
    public void fixupAppDir(String path) {
        Matcher m = appDirPaths().matcher(path == null ? "" : path);
        if (!m.matches()) {
            Slog.e(TAG, "Path " + path + " is not a valid application-specific directory");
        }
    }

    @Override
    public StorageVolume[] getVolumeList(int userId, String callingPackage, int flags) {
        int uid = Binder.getCallingUid();
        if (callingPackage != null && uid != android.os.Process.SYSTEM_UID
                && mPackages.uid(callingPackage) != uid) {
            throw new SecurityException("callingPackage does not match UID");
        }
        File path = new File(volumeRoot());
        String description = Resources.getSystem().getString(
                com.android.internal.R.string.storage_internal);
        return new StorageVolume[] {
            new StorageVolume("stub_primary", path, path, description, true /* primary */,
                    false /* removable */, true /* emulated */, false /* externallyManaged */,
                    false /* allowMassStorage */, 0L /* maxFileSize */, new UserHandle(userId),
                    null /* uuid */, null /* fsUuid */, Environment.MEDIA_MOUNTED)
        };
    }
}
