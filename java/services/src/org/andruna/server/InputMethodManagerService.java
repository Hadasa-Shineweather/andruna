package org.andruna.server;

import android.os.Parcel;
import android.os.RemoteException;
import android.view.inputmethod.InputMethodInfo;

import com.android.internal.inputmethod.IImeTracker;
import com.android.internal.inputmethod.IInputMethodClient;
import com.android.internal.inputmethod.IRemoteInputConnection;
import com.android.internal.inputmethod.InputMethodInfoSafeList;
import com.android.internal.view.IInputMethodManager;

import org.andruna.server.gen.UnsupportedIInputMethodManager;

import java.util.Collections;

/**
 * {@code input_method}: a system with no input method installed, as Android
 * behaves when no IME is enabled: clients register, the lists are empty,
 * there is no current input method, and focus changes bind nothing.
 * Windows text input comes later through an input method of Andruna's.
 *
 * <p>Implemented: addClient, getInputMethodList, getEnabledInputMethodList,
 * getCurrentInputMethodInfoAsUser, startInputOrWindowGainedFocus (nothing
 * to bind), getImeTrackerService (null: no IME request tracker, which the
 * framework's IInputMethodManagerGlobalInvoker takes as "do not track").
 * Other methods: Android's unsupported path.
 */
public final class InputMethodManagerService extends UnsupportedIInputMethodManager {
    public static final String NAME = "input_method";
    private final Coverage mCoverage;

    public InputMethodManagerService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IInputMethodManager.Stub.class);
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
    public void addClient(IInputMethodClient client, IRemoteInputConnection inputmethod,
            int untrustedDisplayId) {
    }

    @Override
    public InputMethodInfoSafeList getInputMethodList(int userId, int directBootAwareness) {
        return InputMethodInfoSafeList.create(Collections.emptyList());
    }

    @Override
    public InputMethodInfoSafeList getEnabledInputMethodList(int userId) {
        return InputMethodInfoSafeList.create(Collections.emptyList());
    }

    @Override
    public InputMethodInfo getCurrentInputMethodInfoAsUser(int userId) {
        return null;
    }

    @Override
    public IImeTracker getImeTrackerService() {
        return null;
    }

    @Override
    public void startInputOrWindowGainedFocus(int startInputReason, IInputMethodClient client,
            android.os.IBinder windowToken, int startInputFlags, int softInputMode,
            int windowFlags, android.view.inputmethod.EditorInfo editorInfo,
            IRemoteInputConnection inputConnection,
            com.android.internal.inputmethod.IRemoteAccessibilityInputConnection
                    remoteAccessibilityInputConnection,
            com.android.internal.inputmethod.IRemoteComputerControlInputConnection
                    remoteComputerControlInputConnection,
            int unverifiedTargetSdkVersion, int userId,
            android.os.ResultReceiver imeBackCallbackReceiver, boolean imeRequestedVisible,
            int startInputSeq) {
        // No input method: nothing to bind.
    }
}
