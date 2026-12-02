package org.andruna.server;

import android.app.ActivityManager;
import android.app.AlarmManager;
import android.app.IAlarmCompleteListener;
import android.app.IAlarmListener;
import android.app.IAlarmManager;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.os.Binder;
import android.os.IBinder;
import android.os.Parcel;
import android.os.Process;
import android.os.RemoteException;
import android.os.SystemClock;
import android.os.WorkSource;
import android.util.Slog;

import org.andruna.server.gen.UnsupportedIAlarmManager;

/**
 * {@code alarm} (ADR 0105): AlarmManager's alarms, kept and delivered by
 * the system server while it runs.
 *
 * <p>Implemented: set (every type; exact, windowed, inexact and repeating
 * alarms; alarm clocks; PendingIntent and listener alarms), remove,
 * removeAll (the caller's own package), getNextAlarmClock,
 * canScheduleExactAlarms and hasScheduleExactAlarm by Android's rules
 * ({@link ExactAlarms}), getNextWakeFromIdleTime. A PendingIntent alarm is
 * sent as its creator with EXTRA_ALARM_COUNT, as AlarmManagerService
 * does; a listener alarm calls the app's listener.
 *
 * <p>What Android does differently:
 *
 * <ul>
 *   <li>An alarm is delivered at the start of its window (Android may
 *       batch an inexact alarm anywhere in it; the start is the earliest
 *       time it allows).</li>
 *   <li>No wakeups: a {@code _WAKEUP} alarm does not wake a sleeping PC.
 *       An alarm that came due while the PC slept is delivered when the
 *       system server runs again (a repeating one once, with the missed
 *       count), as Android delivers non-wakeup alarms after the device
 *       wakes.</li>
 *   <li>Alarms live as long as the system server (Android keeps them
 *       until reboot too, and drops them when the package is stopped).</li>
 *   <li>No idle (doze) restrictions or quotas: allow-while-idle alarms are
 *       ordinary ones.</li>
 *   <li>setTime and setTimeZone are refused (they need SET_TIME and
 *       SET_TIME_ZONE, which no app gets).</li>
 * </ul>
 */
public final class AlarmManagerService extends UnsupportedIAlarmManager {
    public static final String NAME = "alarm";
    private static final String TAG = "AndrunaAlarmManager";

    private final Control mControl;
    private final Packages mPackages;
    private final Coverage mCoverage;
    private final AlarmQueue<IBinder> mQueue = new AlarmQueue<>(new AlarmQueue.Clock() {
        @Override
        public long elapsed() {
            return SystemClock.elapsedRealtime();
        }

        @Override
        public long wall() {
            return System.currentTimeMillis();
        }
    });
    private final Object mWake = new Object();

    /** What delivery needs. */
    private static final class Payload {
        final PendingIntent operation;
        final IAlarmListener listener;
        final String tag;

        Payload(PendingIntent operation, IAlarmListener listener, String tag) {
            this.operation = operation;
            this.listener = listener;
            this.tag = tag;
        }
    }

    public AlarmManagerService(Control control, Packages packages) {
        super(Permissions.Enforcer.INSTANCE);
        mControl = control;
        mPackages = packages;
        mCoverage = new Coverage(NAME, getClass(), IAlarmManager.Stub.class);
        Thread t = new Thread(this::run, "alarms");
        t.setDaemon(true);
        t.start();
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

    private int targetSdk(String pkg) {
        ApplicationInfo ai = mPackages.applicationInfo(pkg, 0);
        return ai != null ? ai.targetSdkVersion : 0;
    }

    private boolean requests(String pkg, String permission) {
        PackageInfo pi = mPackages.packageInfo(pkg, PackageManager.GET_PERMISSIONS);
        if (pi == null || pi.requestedPermissions == null) {
            return false;
        }
        for (String p : pi.requestedPermissions) {
            if (permission.equals(p)) {
                return true;
            }
        }
        return false;
    }

    private boolean exactAllowed(String pkg, int uid) {
        boolean system = uid < Process.FIRST_APPLICATION_UID;
        boolean schedule = requests(pkg, android.Manifest.permission.SCHEDULE_EXACT_ALARM);
        boolean scheduleGranted = Permissions.check(
                android.Manifest.permission.SCHEDULE_EXACT_ALARM, uid)
                == PackageManager.PERMISSION_GRANTED;
        boolean useExact = requests(pkg, android.Manifest.permission.USE_EXACT_ALARM)
                && Permissions.check(android.Manifest.permission.USE_EXACT_ALARM, uid)
                == PackageManager.PERMISSION_GRANTED;
        return ExactAlarms.allowed(system, targetSdk(pkg), schedule, scheduleGranted, useExact);
    }

    @Override
    public void set(String callingPackage, int type, long triggerAtTime, long windowLength,
            long interval, int flags, PendingIntent operation, IAlarmListener listener,
            String listenerTag, WorkSource workSource, AlarmManager.AlarmClockInfo alarmClock) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, callingPackage);
        if ((operation == null) == (listener == null)) {
            throw new IllegalArgumentException("Alarm needs exactly one of a PendingIntent and"
                    + " a listener");
        }
        if (interval != 0 && listener != null) {
            throw new IllegalArgumentException("Repeating alarms cannot use AlarmReceivers");
        }
        if (workSource != null) {
            throw new SecurityException("AlarmManager.set with a WorkSource needs"
                    + " UPDATE_DEVICE_STATS");
        }
        if (alarmClock != null) {
            windowLength = 0;
        }
        boolean exact = windowLength == 0;
        boolean system = uid < Process.FIRST_APPLICATION_UID;
        if (!system && ExactAlarms.needsPermission(targetSdk(callingPackage), exact,
                listener != null) && !exactAllowed(callingPackage, uid)) {
            throw new SecurityException("Caller " + callingPackage + " needs to hold "
                    + android.Manifest.permission.SCHEDULE_EXACT_ALARM + " or "
                    + android.Manifest.permission.USE_EXACT_ALARM + " to set exact alarms.");
        }
        IBinder key = operation != null ? operation.getTarget().asBinder() : listener.asBinder();
        AlarmQueue.Alarm<IBinder> a = mQueue.set(key, callingPackage, uid, type, triggerAtTime,
                interval, system, new Payload(operation, listener, listenerTag), alarmClock);
        if (listener != null) {
            try {
                key.linkToDeath(() -> mQueue.remove(key), 0);
            } catch (RemoteException e) {
                mQueue.remove(key);
                return;
            }
        }
        Slog.i(TAG, callingPackage + ": alarm type " + type + " in "
                + (a.rtc() ? a.when - System.currentTimeMillis()
                        : a.when - SystemClock.elapsedRealtime()) + " ms"
                + (interval > 0 ? ", every " + a.interval + " ms" : "")
                + (exact ? ", exact" : "") + (listener != null ? ", listener" : ""));
        synchronized (mWake) {
            mWake.notifyAll();
        }
    }

    @Override
    public void remove(PendingIntent operation, IAlarmListener listener) {
        int uid = Binder.getCallingUid();
        IBinder key = operation != null ? operation.getTarget().asBinder()
                : listener != null ? listener.asBinder() : null;
        if (key == null) {
            return;
        }
        mQueue.removeIf(a -> a.key.equals(key)
                && (uid < Process.FIRST_APPLICATION_UID || a.uid == uid));
    }

    /** {@code package-reset}: the package's alarms go. */
    public java.util.Map<String, Integer> forgetPackage(String packageName) {
        return java.util.Map.of("alarms", mQueue.removeIf(a -> a.packageName.equals(packageName)));
    }

    @Override
    public void removeAll(String packageName) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, packageName);
        mQueue.removeIf(a -> a.packageName.equals(packageName));
    }

    @Override
    public AlarmManager.AlarmClockInfo getNextAlarmClock(int userId) {
        AlarmQueue.Alarm<IBinder> a = mQueue.nextAlarmClock();
        return a != null ? (AlarmManager.AlarmClockInfo) a.alarmClock : null;
    }

    @Override
    public boolean canScheduleExactAlarms(String packageName) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, packageName);
        return exactAllowed(packageName, mPackages.uid(packageName));
    }

    @Override
    public boolean hasScheduleExactAlarm(String packageName, int userId) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, packageName);
        int pkgUid = mPackages.uid(packageName);
        return requests(packageName, android.Manifest.permission.SCHEDULE_EXACT_ALARM)
                && Permissions.check(android.Manifest.permission.SCHEDULE_EXACT_ALARM, pkgUid)
                == PackageManager.PERMISSION_GRANTED;
    }

    @Override
    public long getNextWakeFromIdleTime() {
        return mQueue.nextWakeupElapsed();
    }

    @Override
    public long getPrioritizedAlarmDelay() {
        // AlarmManagerService's default PRIORITY_ALARM_DELAY.
        return 9 * 60 * 1000;
    }

    // --- delivery ----------------------------------------------------------------

    private void run() {
        while (true) {
            for (AlarmQueue.Alarm<IBinder> a : mQueue.takeDue()) {
                deliver(a);
            }
            long delay = mQueue.delay();
            synchronized (mWake) {
                try {
                    // A wall-clock change moves RTC alarms: look again at
                    // least once a minute.
                    mWake.wait(delay < 0 ? 60_000 : Math.max(1, Math.min(delay, 60_000)));
                } catch (InterruptedException e) {
                    return;
                }
            }
        }
    }

    private void deliver(AlarmQueue.Alarm<IBinder> a) {
        Payload p = (Payload) a.payload;
        try {
            if (p.listener != null) {
                p.listener.doAlarm(new IAlarmCompleteListener.Stub() {
                    @Override
                    public void alarmComplete(IBinder who) {
                    }
                });
            } else {
                IntentSenders.Sender s = IntentSenders.of(p.operation.getTarget());
                if (s == null) {
                    Slog.w(TAG, "alarm of " + a.packageName + ": not a pending intent of"
                            + " this system");
                    return;
                }
                Intent fillIn = new Intent().putExtra(Intent.EXTRA_ALARM_COUNT, a.count);
                int r = s.dispatch(0, fillIn, null, null, null);
                if (r == ActivityManager.START_CANCELED) {
                    // AlarmManagerService removes an alarm whose
                    // PendingIntent was cancelled.
                    mQueue.remove(a.key);
                }
            }
            Slog.i(TAG, "alarm of " + a.packageName + " delivered"
                    + (a.count > 1 ? " (" + a.count + " due)" : ""));
        } catch (RemoteException e) {
            Slog.w(TAG, "alarm listener of " + a.packageName + " is gone");
            mQueue.remove(a.key);
        }
    }

}
