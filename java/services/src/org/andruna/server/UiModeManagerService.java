package org.andruna.server;

import android.app.IUiModeManager;
import android.app.IUiModeManagerCallback;
import android.app.UiModeManager;
import android.content.res.Configuration;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIUiModeManager;

import java.util.List;

/**
 * {@code uimode} (ADR 0139): a PC is a normal device (not a car, desk dock,
 * TV, watch or VR headset), and its night mode follows Windows' app theme,
 * which sysd reads for each task window's configuration (the night bits of
 * its {@code uiMode}). Apps cannot change the system's night mode (Windows
 * owns it): setNightMode and setNightModeActivated change nothing; an app's
 * own night mode ({@code setApplicationNightMode}) is applied by its own
 * configuration overrides in the app, as on Android.
 *
 * <p>Implemented: getCurrentModeType, getNightMode, setNightMode,
 * setApplicationNightMode, isUiModeLocked, isNightModeLocked,
 * setNightModeActivated, getContrast, getForceInvertState, addCallback,
 * removeCallback, getProjectingPackages, getActiveProjectionTypes. Other
 * methods: Android's unsupported path.
 */
public final class UiModeManagerService extends UnsupportedIUiModeManager {
    public static final String NAME = "uimode";

    private final Coverage mCoverage;

    public UiModeManagerService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IUiModeManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    /** Whether Windows' app theme is dark (the last task configuration sysd sent). */
    static boolean night() {
        return (TaskConfig.lastUiMode() & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
    }

    @Override
    public int getCurrentModeType(int displayId) {
        return Configuration.UI_MODE_TYPE_NORMAL;
    }

    @Override
    public int getNightMode(int displayId) {
        return night() ? UiModeManager.MODE_NIGHT_YES : UiModeManager.MODE_NIGHT_NO;
    }

    @Override
    public void setNightMode(int mode) {
        // Windows' setting decides; an app does not change it.
    }

    @Override
    public void setApplicationNightMode(int mode) {
        // Applied in the app (AppCompat and Activity configuration overrides).
    }

    @Override
    public boolean isUiModeLocked() {
        return true;
    }

    @Override
    public boolean isNightModeLocked() {
        return true;
    }

    @Override
    public boolean setNightModeActivated(boolean active) {
        return false;
    }

    @Override
    public float getContrast(int userId) {
        return 0f;
    }

    @Override
    public int getForceInvertState(int userId) {
        return 0;
    }

    @Override
    public void addCallback(IUiModeManagerCallback callback, int userId) {
    }

    @Override
    public void removeCallback(IUiModeManagerCallback callback, int userId) {
    }

    @Override
    public List<String> getProjectingPackages(int projectionType) {
        return List.of();
    }

    @Override
    public int getActiveProjectionTypes() {
        return 0;
    }
}
