package org.andruna.server;

import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.util.Slog;
import android.view.IWindow;
import android.view.IWindowSession;
import android.view.InputChannel;
import android.view.SurfaceControl;
import android.view.WindowManager;
import android.view.WindowManagerGlobal;
import android.view.WindowRelayoutResult;
import android.window.OnBackInvokedCallbackInfo;

import org.andruna.server.gen.UnsupportedIWindowSession;

/**
 * One app process's window session. A window is added to the display and
 * gets an input channel (no input arrives on it yet); relayout gives it the
 * display's frame and no surface, which is what ViewRootImpl sees for a
 * window the system does not show: it lays out and does not draw. Surfaces
 * come with the compositor integration (ADR 0032).
 *
 * <p>Implemented: addToDisplay, addToDisplayAsUser, relayout, finishDrawing,
 * remove, setOnBackInvokedCallbackInfo. Other methods: Android's
 * unsupported path.
 */
public final class WindowSession extends UnsupportedIWindowSession {
    private static final String TAG = "AndrunaWindowSession";
    private final Control.DisplaySpec mDisplay;
    private final Coverage mCoverage;

    WindowSession(Control.DisplaySpec display) {
        mDisplay = display;
        mCoverage = new Coverage("window.session", getClass(), IWindowSession.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    private void frames(WindowRelayoutResult r) {
        if (r != null && r.frames != null) {
            r.frames.frame.set(0, 0, mDisplay.width, mDisplay.height);
            r.frames.displayFrame.set(0, 0, mDisplay.width, mDisplay.height);
            r.frames.parentFrame.set(0, 0, mDisplay.width, mDisplay.height);
        }
    }

    @Override
    public int addToDisplay(IWindow window, WindowManager.LayoutParams attrs, int viewVisibility,
            int layerStackId, int requestedVisibleTypes, InputChannel outInputChannel,
            WindowRelayoutResult result) {
        return addToDisplayAsUser(window, attrs, viewVisibility, layerStackId, 0,
                requestedVisibleTypes, outInputChannel, result);
    }

    @Override
    public int addToDisplayAsUser(IWindow window, WindowManager.LayoutParams attrs,
            int viewVisibility, int layerStackId, int userId, int requestedVisibleTypes,
            InputChannel outInputChannel, WindowRelayoutResult result) {
        if (outInputChannel != null) {
            InputChannel[] pair = InputChannel.openInputChannelPair(
                    attrs != null ? String.valueOf(attrs.getTitle()) : "window");
            // The server end stays here; input is not delivered yet.
            pair[1].copyTo(outInputChannel);
        }
        frames(result);
        Slog.i(TAG, "window added: " + (attrs != null ? attrs.getTitle() : "?"));
        return WindowManagerGlobal.ADD_OKAY;
    }

    @Override
    public void remove(IBinder clientToken) {
    }

    @Override
    public int relayout(IWindow window, WindowManager.LayoutParams attrs, int requestedWidth,
            int requestedHeight, int viewVisibility, int flags, int seq, int lastSyncSeqId,
            WindowRelayoutResult outRelayoutResult, SurfaceControl outSurface) {
        frames(outRelayoutResult);
        // No surface: outSurface stays invalid.
        return 0;
    }

    @Override
    public void finishDrawing(IWindow window, SurfaceControl.Transaction postDrawTransaction,
            int seqId) {
    }

    @Override
    public void setOnBackInvokedCallbackInfo(IWindow window,
            OnBackInvokedCallbackInfo callbackInfo) {
    }
}
