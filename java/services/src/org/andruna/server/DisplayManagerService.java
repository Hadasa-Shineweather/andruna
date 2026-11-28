package org.andruna.server;

import android.app.WindowConfiguration;
import android.content.res.Configuration;
import android.graphics.Rect;
import android.hardware.OverlayProperties;
import android.hardware.display.IDisplayManager;
import android.hardware.display.IDisplayManagerCallback;
import android.os.LocaleList;
import android.os.Parcel;
import android.os.RemoteException;
import android.view.Display;
import android.view.DisplayInfo;
import android.view.Surface;

import org.andruna.server.gen.UnsupportedIDisplayManager;

/**
 * {@code display}: one display, the PC's primary monitor as sysd measured it
 * (size in pixels, effective DPI, refresh rate). It is display 0, the
 * default display, always on.
 *
 * <p>Implemented: getDisplayInfo, getDisplayIds, registerCallback,
 * registerCallbackWithEventMask (callbacks are kept; the display does not
 * change yet), getPreferredWideGamutColorSpaceId (sRGB: no wide color gamut
 * is reported), getOverlaySupport (none). Other methods: Android's
 * unsupported path.
 */
public final class DisplayManagerService extends UnsupportedIDisplayManager {
    public static final String NAME = "display";
    private final Control.DisplaySpec mSpec;
    private final Coverage mCoverage;

    public DisplayManagerService(Control.DisplaySpec spec) {
        super(Permissions.Enforcer.INSTANCE);
        mSpec = spec;
        mCoverage = new Coverage(NAME, getClass(), IDisplayManager.Stub.class);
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

    /** The display's DisplayInfo. */
    public static DisplayInfo info(Control.DisplaySpec s) {
        DisplayInfo d = new DisplayInfo();
        d.layerStack = 0;
        d.flags = Display.FLAG_SUPPORTS_PROTECTED_BUFFERS | Display.FLAG_TRUSTED;
        d.type = Display.TYPE_INTERNAL;
        d.displayId = Display.DEFAULT_DISPLAY;
        d.displayGroupId = 0;
        d.name = "Built-in Screen";
        d.uniqueId = "local:0";
        d.appWidth = s.width;
        d.appHeight = s.height;
        d.logicalWidth = s.width;
        d.logicalHeight = s.height;
        int small = Math.min(s.width, s.height);
        int large = Math.max(s.width, s.height);
        d.smallestNominalAppWidth = small;
        d.smallestNominalAppHeight = small;
        d.largestNominalAppWidth = large;
        d.largestNominalAppHeight = large;
        d.rotation = Surface.ROTATION_0;
        Display.Mode mode = new Display.Mode(1, s.width, s.height, s.refreshRate);
        d.modeId = 1;
        d.defaultModeId = 1;
        d.userPreferredModeId = 1;
        d.supportedModes = new Display.Mode[] {mode};
        d.supportedRefreshRates = new float[] {s.refreshRate};
        d.renderFrameRate = s.refreshRate;
        d.colorMode = Display.COLOR_MODE_DEFAULT;
        d.supportedColorModes = new int[] {Display.COLOR_MODE_DEFAULT};
        d.logicalDensityDpi = s.dpi;
        d.physicalXDpi = s.dpi;
        d.physicalYDpi = s.dpi;
        d.appVsyncOffsetNanos = 0;
        d.presentationDeadlineNanos = (long) (1_000_000_000L / Math.max(1f, s.refreshRate));
        d.state = Display.STATE_ON;
        d.committedState = Display.STATE_ON;
        d.ownerUid = android.os.Process.SYSTEM_UID;
        d.ownerPackageName = "android";
        d.installOrientation = Surface.ROTATION_0;
        d.brightnessMinimum = 0f;
        d.brightnessMaximum = 1f;
        d.brightnessDefault = 0.5f;
        d.canHostTasks = true;
        return d;
    }

    /** The global configuration of the display (density from its DPI). */
    public static Configuration configuration(Control.DisplaySpec s) {
        Configuration c = new Configuration();
        c.setToDefaults();
        c.setLocales(LocaleList.getDefault());
        c.densityDpi = s.dpi;
        float scale = s.dpi / (float) android.util.DisplayMetrics.DENSITY_DEFAULT;
        c.screenWidthDp = (int) (s.width / scale);
        c.screenHeightDp = (int) (s.height / scale);
        c.smallestScreenWidthDp = Math.min(c.screenWidthDp, c.screenHeightDp);
        c.orientation = s.width >= s.height ? Configuration.ORIENTATION_LANDSCAPE
                : Configuration.ORIENTATION_PORTRAIT;
        int size = c.smallestScreenWidthDp >= 720 ? Configuration.SCREENLAYOUT_SIZE_XLARGE
                : c.smallestScreenWidthDp >= 600 ? Configuration.SCREENLAYOUT_SIZE_LARGE
                : Configuration.SCREENLAYOUT_SIZE_NORMAL;
        c.screenLayout = size | Configuration.SCREENLAYOUT_LONG_NO
                | Configuration.SCREENLAYOUT_LAYOUTDIR_LTR;
        c.uiMode = Configuration.UI_MODE_TYPE_NORMAL | Configuration.UI_MODE_NIGHT_NO;
        // A PC has a keyboard; touch and navigation are not known here.
        c.keyboard = Configuration.KEYBOARD_QWERTY;
        c.keyboardHidden = Configuration.KEYBOARDHIDDEN_NO;
        c.hardKeyboardHidden = Configuration.HARDKEYBOARDHIDDEN_NO;
        Rect bounds = new Rect(0, 0, s.width, s.height);
        c.windowConfiguration.setBounds(bounds);
        c.windowConfiguration.setAppBounds(bounds);
        c.windowConfiguration.setMaxBounds(bounds);
        c.windowConfiguration.setWindowingMode(WindowConfiguration.WINDOWING_MODE_FULLSCREEN);
        c.windowConfiguration.setDisplayRotation(Surface.ROTATION_0);
        c.seq = 1;
        return c;
    }

    @Override
    public DisplayInfo getDisplayInfo(int displayId) {
        return displayId == Display.DEFAULT_DISPLAY ? info(mSpec) : null;
    }

    @Override
    public int[] getDisplayIds(boolean includeDisabled) {
        return new int[] {Display.DEFAULT_DISPLAY};
    }

    @Override
    public void registerCallback(IDisplayManagerCallback callback) {
        // The display does not change yet; nothing to deliver.
    }

    @Override
    public void registerCallbackWithEventMask(IDisplayManagerCallback callback, long eventsMask) {
        // As registerCallback.
    }

    @Override
    public int getPreferredWideGamutColorSpaceId() {
        return android.graphics.ColorSpace.Named.SRGB.ordinal();
    }

    @Override
    public OverlayProperties getOverlaySupport() {
        return null;
    }
}
