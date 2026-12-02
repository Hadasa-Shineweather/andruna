package org.andruna.server;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.ResultInfo;
import android.app.servertransaction.ActivityResultItem;
import android.app.servertransaction.ClientTransaction;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Binder;
import android.os.IBinder;
import android.os.RemoteException;
import android.util.Slog;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

/**
 * Runtime permission requests (ADR 0134): an app's {@code requestPermissions}
 * starts {@code ACTION_REQUEST_PERMISSIONS} for a result; the system server
 * answers it itself, as {@link Pickers} answers a picker. It forwards the
 * permissions to sysd ({@code PERM_REQUEST}), which asks the user (one
 * dialog per permission group, shown by the manager), stores the answers
 * and announces the package's new permissions; the results go to the
 * calling activity ({@code ActivityResultItem}), which takes them through
 * onPause, onRequestPermissionsResult and onResume as when the permission
 * controller's activity finishes on Android. There is no permission
 * controller process.
 *
 * <p>The result is {@code RESULT_OK} with the permission names and a grant
 * result for each; when sysd cannot be reached every permission the app
 * does not hold already is denied.
 */
public final class PermissionRequests {
    private static final String TAG = "AndrunaPermissions";

    private final Control mControl;
    private final ActivityTaskManagerService mAtm;

    PermissionRequests(Control control, ActivityTaskManagerService atm) {
        mControl = control;
        mAtm = atm;
    }

    /** Whether {@code intent} is a permission request. */
    static boolean matches(Intent intent) {
        return intent != null
                && PackageManager.ACTION_REQUEST_PERMISSIONS.equals(intent.getAction());
    }

    /** The result intent for {@code names} and their results. */
    static Intent resultData(String[] names, boolean[] granted) {
        int[] results = new int[names.length];
        for (int i = 0; i < names.length; i++) {
            results[i] = granted != null && i < granted.length && granted[i]
                    ? PackageManager.PERMISSION_GRANTED : PackageManager.PERMISSION_DENIED;
        }
        Intent data = new Intent(PackageManager.ACTION_REQUEST_PERMISSIONS);
        data.putExtra(PackageManager.EXTRA_REQUEST_PERMISSIONS_NAMES, names);
        data.putExtra(PackageManager.EXTRA_REQUEST_PERMISSIONS_RESULTS, results);
        return data;
    }

    /**
     * Starts a request for the activity {@code resultTo}; returns
     * {@code START_SUCCESS} at once (the dialog waits for the user on a
     * thread of its own) or an error code.
     */
    int start(String callingPackage, Intent intent, IBinder resultTo, String resultWho,
            int requestCode) {
        ActivityTaskManagerService.ActivityRecord r = resultTo != null ? mAtm.record(resultTo)
                : null;
        if (r == null || r.uid != Binder.getCallingUid()) {
            Slog.w(TAG, "permission request without a calling activity of uid "
                    + Binder.getCallingUid());
            return ActivityManager.START_CLASS_NOT_FOUND;
        }
        String[] names = intent.getStringArrayExtra(PackageManager.EXTRA_REQUEST_PERMISSIONS_NAMES);
        if (names == null) {
            names = new String[0];
        }
        BrokerCodec.Caller caller = Broker.caller(mControl, callingPackage);
        String[] asked = names;
        Thread t = new Thread(() -> request(r, caller, asked, resultWho, requestCode),
                "andruna-permissions-" + caller.packageName);
        t.setDaemon(true);
        t.start();
        Slog.i(TAG, "requestPermissions " + Arrays.toString(names) + " for "
                + r.component.flattenToShortString() + " (request " + requestCode + ")");
        return ActivityManager.START_SUCCESS;
    }

    private void request(ActivityTaskManagerService.ActivityRecord r,
            BrokerCodec.Caller caller, String[] names, String resultWho, int requestCode) {
        boolean[] granted = new boolean[names.length];
        try {
            if (names.length > 0) {
                Broker b = Broker.get(Broker.CALL_TIMEOUT_MS);
                if (b == null) {
                    throw new IOException("sysd's broker channel is not connected");
                }
                BrokerCodec.Message call = BrokerCodec.call(BrokerCodec.PERM_REQUEST, caller);
                call.permissions = new ArrayList<>(Arrays.asList(names));
                BrokerCodec.Message reply = b.call(call, 0);
                if (reply.kind != BrokerCodec.PERM_RESULTS || reply.results == null
                        || reply.results.length != names.length) {
                    throw Broker.exception(reply);
                }
                granted = reply.results;
            }
        } catch (IOException | RuntimeException e) {
            Slog.w(TAG, "permission request of " + caller.packageName + " failed: "
                    + e.getMessage());
            for (int i = 0; i < names.length; i++) {
                granted[i] = Permissions.check(names[i], r.uid)
                        == PackageManager.PERMISSION_GRANTED;
            }
        }
        List<String> now = new ArrayList<>();
        for (int i = 0; i < names.length; i++) {
            if (granted[i]) {
                now.add(names[i]);
            }
        }
        // sysd announces the same over the control channel; until that
        // line arrives, checks already see the grants.
        mControl.addGranted(caller.packageName, now);
        Slog.i(TAG, "requestPermissions for " + caller.packageName + ": "
                + Arrays.toString(names) + " -> " + Arrays.toString(granted));
        if (requestCode < 0 || mAtm.record(r.token) == null) {
            return;
        }
        try {
            ClientTransaction t = new ClientTransaction(r.app);
            t.addTransactionItem(new ActivityResultItem(r.token, Collections.singletonList(
                    new ResultInfo(resultWho, requestCode, Activity.RESULT_OK,
                            resultData(names, granted)))));
            r.app.scheduleTransaction(t);
        } catch (RemoteException e) {
            Slog.w(TAG, "the activity is gone: " + e.getMessage());
        }
    }
}
