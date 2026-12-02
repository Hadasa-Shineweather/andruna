package org.andruna.server;

import android.accessibilityservice.AccessibilityServiceInfo;
import android.content.pm.ParceledListSlice;
import android.graphics.Color;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.view.IWindow;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.IAccessibilityInteractionConnection;
import android.view.accessibility.IAccessibilityManager;
import android.view.accessibility.IAccessibilityManagerClient;

import org.andruna.server.gen.UnsupportedIAccessibilityManager;

import java.util.List;

/**
 * {@code accessibility} (ADR 0139): Android's accessibility manager with no
 * accessibility service installed or enabled. Windows' own assistive
 * technology (Narrator, screen readers) works with Windows' accessibility
 * interfaces, which Andruna does not bridge yet; to apps, accessibility is
 * off: no services, no touch exploration, events are accepted and go
 * nowhere. Clients (each app's AccessibilityManager) register and get the
 * state "nothing enabled"; their state listeners are never called, since
 * the state does not change.
 *
 * <p>Implemented: addClient, removeClient, getEnabledAccessibilityServiceList,
 * getInstalledAccessibilityServiceList, sendAccessibilityEvent, interrupt,
 * getRecommendedTimeoutMillis, getFocusStrokeWidth, getFocusColor,
 * getAccessibilityShortcutTargets, isAudioDescriptionByDefaultEnabled,
 * addAccessibilityInteractionConnection,
 * removeAccessibilityInteractionConnection, getWindowToken,
 * setSystemAudioCaptioningEnabled, isSystemAudioCaptioningUiEnabled. Other
 * methods: Android's unsupported path.
 */
public final class AccessibilityManagerService extends UnsupportedIAccessibilityManager {
    public static final String NAME = "accessibility";

    private final Coverage mCoverage;

    public AccessibilityManagerService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IAccessibilityManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    /** The client's state flags (AccessibilityManager.STATE_FLAG_*): none set. */
    @Override
    public long addClient(IAccessibilityManagerClient client, int userId) {
        return 0;
    }

    @Override
    public boolean removeClient(IAccessibilityManagerClient client, int userId) {
        return true;
    }

    @Override
    public List<AccessibilityServiceInfo> getEnabledAccessibilityServiceList(int feedbackType,
            int userId) {
        return List.of();
    }

    @Override
    public ParceledListSlice<AccessibilityServiceInfo> getInstalledAccessibilityServiceList(
            int userId) {
        return ParceledListSlice.emptyList();
    }

    @Override
    public void sendAccessibilityEvent(AccessibilityEvent event, int userId) {
        // No service listens.
    }

    @Override
    public void interrupt(int userId) {
    }

    @Override
    public long getRecommendedTimeoutMillis() {
        return 0;
    }

    /** Android's default focus indicator: 4 px, the framework's accessibility focus color. */
    @Override
    public int getFocusStrokeWidth() {
        return 4;
    }

    @Override
    public int getFocusColor() {
        return Color.parseColor("#bf39b500");
    }

    @Override
    public List<String> getAccessibilityShortcutTargets(int shortcutType, int userId) {
        return List.of();
    }

    @Override
    public boolean isAudioDescriptionByDefaultEnabled() {
        return false;
    }

    @Override
    public int addAccessibilityInteractionConnection(IWindow window, IBinder leashToken,
            IAccessibilityInteractionConnection connection, String packageName, int userId) {
        // No service queries windows; the window id is not used.
        return -1;
    }

    @Override
    public void removeAccessibilityInteractionConnection(IWindow window) {
    }

    @Override
    public IBinder getWindowToken(int windowId, int userId) {
        return null;
    }

    @Override
    public void setSystemAudioCaptioningEnabled(boolean enabled, int userId) {
    }

    @Override
    public boolean isSystemAudioCaptioningUiEnabled(int userId) {
        return false;
    }
}
