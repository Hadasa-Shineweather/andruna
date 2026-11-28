package org.andruna.server;

import android.os.Parcel;
import android.os.RemoteException;
import android.view.IWindowManager;
import android.view.IWindowSession;
import android.view.IWindowSessionCallback;

import org.andruna.server.gen.UnsupportedIWindowManager;

/**
 * {@code window}: window sessions for app processes ({@link WindowSession}).
 * Windows are headless until the compositor gives them surfaces.
 *
 * <p>Implemented: openSession, getCurrentAnimatorScale (1, the default of
 * the animator duration scale setting), hasNavigationBar (false: a PC has
 * no navigation bar). Other methods: Android's unsupported path.
 */
public final class WindowManagerService extends UnsupportedIWindowManager {
    public static final String NAME = "window";
    private final Control.DisplaySpec mDisplay;
    private final Coverage mCoverage;

    public WindowManagerService(Control.DisplaySpec display) {
        super(Permissions.Enforcer.INSTANCE);
        mDisplay = display;
        mCoverage = new Coverage(NAME, getClass(), IWindowManager.Stub.class);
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
    public IWindowSession openSession(IWindowSessionCallback callback) {
        return new WindowSession(mDisplay);
    }

    @Override
    public float getCurrentAnimatorScale() {
        return 1.0f;
    }

    @Override
    public boolean hasNavigationBar(int displayId) {
        return false;
    }
}
