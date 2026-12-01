package org.andruna.server;

import android.app.HandoffActivityData;
import android.app.IActivityClientController;
import android.content.Intent;
import android.content.res.Configuration;
import android.os.Binder;
import android.os.Bundle;
import android.os.IBinder;
import android.os.Parcel;
import android.os.PersistableBundle;
import android.os.RemoteException;
import android.util.Slog;
import android.view.Display;
import android.window.SizeConfigurationBuckets;

import org.andruna.server.gen.UnsupportedIActivityClientController;

/**
 * The activities' reports to the system (ActivityClient in the app): the
 * lifecycle states they reached. A resumed activity is reported to sysd
 * ({@code @andruna resumed <package> <component> <pid>}).
 *
 * <p>Implemented: activityIdle, activityResumed, activityTopResumedStateLost,
 * activityPaused, activityStopped, activityDestroyed, finishActivity,
 * reportSizeConfigurations, getDisplayId. Other methods: Android's
 * unsupported path.
 */
public final class ActivityClientController extends UnsupportedIActivityClientController {
    private static final String TAG = "AndrunaActivityClient";
    private final ActivityTaskManagerService mAtm;
    private final Coverage mCoverage;

    ActivityClientController(ActivityTaskManagerService atm) {
        mAtm = atm;
        mCoverage = new Coverage("activity_task.client", getClass(),
                IActivityClientController.Stub.class);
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

    /** The caller's own activity, or null (a token of another app). */
    private ActivityTaskManagerService.ActivityRecord own(IBinder token) {
        ActivityTaskManagerService.ActivityRecord r = mAtm.record(token);
        if (r == null || r.uid != Binder.getCallingUid()) {
            return null;
        }
        return r;
    }

    private void state(IBinder token, String state) {
        ActivityTaskManagerService.ActivityRecord r = own(token);
        if (r != null) {
            r.state = state;
            Slog.i(TAG, r.component.flattenToShortString() + " " + state);
        }
    }

    @Override
    public void activityIdle(IBinder token, Configuration config, boolean stopProfiling) {
        state(token, "idle");
    }

    @Override
    public void activityResumed(IBinder token, boolean handleSplashScreenExit) {
        ActivityTaskManagerService.ActivityRecord r = own(token);
        if (r == null) {
            return;
        }
        r.state = "resumed";
        Control.reply("resumed " + r.component.getPackageName() + " "
                + r.component.flattenToShortString() + " " + r.pid);
    }

    @Override
    public void activityTopResumedStateLost(IBinder token) {
        state(token, "top-resumed-lost");
    }

    @Override
    public void activityPaused(IBinder token) {
        state(token, "paused");
    }

    @Override
    public void activityStopped(IBinder token, Bundle state, PersistableBundle persistentState,
            HandoffActivityData handoffActivityData, CharSequence description) {
        state(token, "stopped");
    }

    @Override
    public void activityDestroyed(IBinder token) {
        state(token, "destroyed");
        mAtm.remove(token);
    }

    /**
     * The activity finishes: it is destroyed (the app's transaction executor
     * takes it through onPause and onStop first), as ActivityRecord.finishIfPossible
     * does; the activity it was started from gets its result and resumes.
     */
    @Override
    public boolean finishActivity(IBinder token, int resultCode, Intent resultData,
            int finishTask) {
        ActivityTaskManagerService.ActivityRecord r = own(token);
        if (r == null) {
            return false;
        }
        long ident = Binder.clearCallingIdentity();
        try {
            mAtm.destroy(r);
            mAtm.finished(r, resultCode, resultData);
        } catch (RemoteException e) {
            Slog.w(TAG, "cannot finish " + r.component.flattenToShortString(), e);
            return false;
        } finally {
            Binder.restoreCallingIdentity(ident);
        }
        return true;
    }

    @Override
    public void reportSizeConfigurations(IBinder token, SizeConfigurationBuckets sizeConfigurations) {
        // The size buckets of the activity's resources: size changes within
        // them do not relaunch it (ConfigChanges).
        ActivityTaskManagerService.ActivityRecord r = own(token);
        if (r != null) {
            mAtm.setSizeBuckets(r, sizeConfigurations);
        }
    }

    @Override
    public int getDisplayId(IBinder activityToken) {
        return own(activityToken) != null ? Display.DEFAULT_DISPLAY : Display.INVALID_DISPLAY;
    }
}
