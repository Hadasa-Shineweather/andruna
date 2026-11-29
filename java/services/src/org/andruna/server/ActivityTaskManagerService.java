package org.andruna.server;

import android.app.ActivityManager;
import android.app.IActivityClientController;
import android.app.IActivityTaskManager;
import android.app.IApplicationThread;
import android.app.servertransaction.ClientTransaction;
import android.app.servertransaction.DestroyActivityItem;
import android.app.servertransaction.LaunchActivityItem;
import android.app.servertransaction.ResumeActivityItem;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.os.Binder;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.util.Slog;
import android.view.Display;
import android.window.ActivityWindowInfo;

import org.andruna.server.gen.UnsupportedIActivityTaskManager;

import java.util.HashMap;
import java.util.Map;

/**
 * {@code activity_task}: starts activities in attached app processes the
 * way ActivityTaskSupervisor.realStartActivityLocked does, with one
 * ClientTransaction holding a LaunchActivityItem and a ResumeActivityItem,
 * and keeps the activities' records for {@link ActivityClientController}.
 *
 * <p>Implemented: getActivityClientController. Starting activities by
 * Intent from apps (startActivity) is not yet implemented: Android's
 * unsupported path. The activity of an app sysd started is launched when
 * the process attaches ({@link ActivityManagerService}).
 */
public final class ActivityTaskManagerService extends UnsupportedIActivityTaskManager {
    public static final String NAME = "activity_task";
    private static final String TAG = "AndrunaActivityTask";

    /** One activity: its token is the Binder the app knows it by. */
    public static final class ActivityRecord {
        public final IBinder token = new Binder();
        public final ComponentName component;
        public final int pid;
        public final int uid;
        public final IApplicationThread app;
        public String state = "launching";

        ActivityRecord(ComponentName component, int pid, int uid, IApplicationThread app) {
            this.component = component;
            this.pid = pid;
            this.uid = uid;
            this.app = app;
        }
    }

    private final Map<IBinder, ActivityRecord> mActivities = new HashMap<>();
    private final ActivityClientController mClient;
    private final Coverage mCoverage;
    private final Control.DisplaySpec mDisplay;

    public ActivityTaskManagerService(Control.DisplaySpec display) {
        super(Permissions.Enforcer.INSTANCE);
        mDisplay = display;
        mClient = new ActivityClientController(this);
        mCoverage = new Coverage(NAME, getClass(), IActivityTaskManager.Stub.class);
    }

    public Coverage coverage() {
        return mCoverage;
    }

    public ActivityClientController client() {
        return mClient;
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
    public IActivityClientController getActivityClientController() {
        return mClient;
    }

    public synchronized ActivityRecord record(IBinder token) {
        return mActivities.get(token);
    }

    synchronized void remove(IBinder token) {
        mActivities.remove(token);
    }

    /** Asks the app to destroy {@code r} (finishing). */
    void destroy(ActivityRecord r) throws RemoteException {
        synchronized (this) {
            r.state = "finishing";
        }
        ClientTransaction t = new ClientTransaction(r.app);
        t.addTransactionItem(new DestroyActivityItem(r.token, true /* finishing */));
        Slog.i(TAG, "finishing " + r.component.flattenToShortString());
        r.app.scheduleTransaction(t);
    }

    /**
     * Launches {@code info} in the attached process {@code app} and asks
     * it to resume the activity.
     */
    public void launch(IApplicationThread app, ActivityInfo info, int pid, int uid)
            throws RemoteException {
        ComponentName cn = new ComponentName(info.packageName, info.name);
        ActivityRecord r = new ActivityRecord(cn, pid, uid, app);
        synchronized (this) {
            mActivities.put(r.token, r);
        }
        Intent intent = new Intent(Intent.ACTION_MAIN)
                .addCategory(Intent.CATEGORY_LAUNCHER)
                .setComponent(cn)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        Configuration global = DisplayManagerService.configuration(mDisplay);
        ActivityWindowInfo windowInfo = new ActivityWindowInfo();
        LaunchActivityItem launch = new LaunchActivityItem(r.token, intent,
                System.identityHashCode(r), info, global, new Configuration(),
                0 /* deviceId */, null /* referrer */, null /* voiceInteractor */,
                ActivityManager.PROCESS_STATE_TOP, null /* state */, null /* persistentState */,
                null /* pendingResults */, null /* pendingNewIntents */,
                null /* sceneTransitionInfo */, true /* isForward */, null /* profilerInfo */,
                new Binder() /* assistToken */, mClient, new Binder() /* shareableActivityToken */,
                false /* launchedFromBubble */, null /* taskFragmentToken */,
                new Binder() /* initialCallerInfoAccessToken */, windowInfo,
                Display.DEFAULT_DISPLAY);
        ResumeActivityItem resume = new ResumeActivityItem(r.token, true /* isForward */,
                false /* shouldSendCompatFakeFocus */);
        ClientTransaction t = new ClientTransaction(app);
        t.addTransactionItem(launch);
        t.addTransactionItem(resume);
        Slog.i(TAG, "launching " + cn.flattenToShortString() + " in pid " + pid);
        app.scheduleTransaction(t);
    }
}
