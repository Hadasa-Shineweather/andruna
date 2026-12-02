package org.andruna.server;

import android.app.IWallpaperManager;
import android.app.IWallpaperManagerCallback;
import android.app.WallpaperColors;
import android.app.WallpaperInfo;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIWallpaperManager;

/**
 * {@code wallpaper}: a device that does not support wallpapers for apps.
 * The Windows desktop has its own wallpaper, which Android apps cannot
 * read or set here, so {@code isWallpaperSupported} is false, as on
 * Android devices without wallpaper support. Apps that derive their
 * colors from the wallpaper (Material You's dynamic colors) get no
 * wallpaper colors (null, as Android answers before a wallpaper has
 * colors) and fall back to their own palette.
 *
 * <p>Implemented: isWallpaperSupported, isSetWallpaperAllowed,
 * getWallpaperColors, registerWallpaperColorsCallback,
 * unregisterWallpaperColorsCallback, getWallpaperInfo,
 * getWallpaperInfoWithFlags, getWallpaperIdForUser, getWidthHint,
 * getHeightHint, isWallpaperBackupEligible, lockScreenWallpaperExists,
 * isStaticWallpaper, getWallpaperDimAmount. Other methods: Android's
 * unsupported path.
 */
public final class WallpaperManagerService extends UnsupportedIWallpaperManager {
    public static final String NAME = "wallpaper";

    private final Coverage mCoverage;

    public WallpaperManagerService() {
        mCoverage = new Coverage(NAME, getClass(), IWallpaperManager.Stub.class);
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
    public boolean isWallpaperSupported(String callingPackage) {
        return false;
    }

    @Override
    public boolean isSetWallpaperAllowed(String callingPackage) {
        return false;
    }

    @Override
    public WallpaperColors getWallpaperColors(int which, int userId, int displayId) {
        return null;
    }

    @Override
    public void registerWallpaperColorsCallback(IWallpaperManagerCallback cb, int userId,
            int displayId) {
        // The colors never change: there is no wallpaper.
    }

    @Override
    public void unregisterWallpaperColorsCallback(IWallpaperManagerCallback cb, int userId,
            int displayId) {
    }

    @Override
    public WallpaperInfo getWallpaperInfo(int userId) {
        return null;
    }

    @Override
    public WallpaperInfo getWallpaperInfoWithFlags(int which, int userId) {
        return null;
    }

    @Override
    public int getWallpaperIdForUser(int which, int userId) {
        return -1;
    }

    @Override
    public int getWidthHint(int displayId) {
        return 0;
    }

    @Override
    public int getHeightHint(int displayId) {
        return 0;
    }

    @Override
    public boolean isWallpaperBackupEligible(int which, int userId) {
        return false;
    }

    @Override
    public boolean lockScreenWallpaperExists() {
        return false;
    }

    @Override
    public boolean isStaticWallpaper(int which) {
        return false;
    }

    @Override
    public float getWallpaperDimAmount() {
        return 0f;
    }
}
