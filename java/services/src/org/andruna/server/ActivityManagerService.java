package org.andruna.server;

import android.app.ActivityManager;
import android.app.ApplicationErrorReport;
import android.app.ContentProviderHolder;
import android.app.IActivityManager;
import android.app.IApplicationThread;
import android.content.ComponentName;
import android.content.IIntentSender;
import android.content.IIntentReceiver;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.content.pm.ProviderInfoList;
import android.content.pm.SystemFeaturesCache;
import android.content.res.CompatibilityInfo;
import android.os.Binder;
import android.os.Build;
import android.os.Bundle;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.SystemClock;
import android.util.ArrayMap;
import android.util.Slog;

import com.android.internal.os.ApplicationSharedMemory;

import org.andruna.server.gen.UnsupportedIActivityManager;

import java.io.FileDescriptor;
import java.io.IOException;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * {@code activity}: app processes attach here. On attachApplication the
 * process is matched to the launch sysd announced (its start sequence
 * number and uid), bound (bindApplication, as ActivityManagerService does)
 * and given its activity ({@link ActivityTaskManagerService#launch}).
 *
 * <p>Implemented: attachApplication, finishAttachApplication,
 * getContentProvider (the settings provider, the providers of sysd's data,
 * {@link BrokerProvider}, and providers app processes published; other
 * authorities have no provider: null, as for an authority nothing provides),
 * publishContentProviders, refContentProvider,
 * removeContentProvider, checkPermission, checkPermissionForDevice, handleApplicationCrash (logged; the
 * app's handler then ends its process), handleApplicationWtf (not fatal),
 * getCurrentUserId, setRenderThread; broadcasts (registerReceiver,
 * unregisterReceiver, broadcastIntent, finishReceiver: {@link Broadcasts})
 * and pending intents (getIntentSender, cancelIntentSender,
 * sendIntentSender: {@link IntentSenders}), ADR 0104. Other methods:
 * Android's unsupported path.
 */
public final class ActivityManagerService extends UnsupportedIActivityManager {
    public static final String NAME = "activity";
    private static final String TAG = "AndrunaActivityManager";

    private final Control mControl;
    private final Packages mPackages;
    private final ActivityTaskManagerService mAtm;
    private final SettingsProvider mSettings;
    private final Map<String, SystemProvider> mBrokerProviders = new HashMap<>();
    private final Coverage mCoverage;
    private final FileDescriptor mSharedMemoryFd;
    /** Bound applications by start sequence, until finishAttachApplication. */
    private final ArrayMap<Long, String> mBinding = new ArrayMap<>();
    /** Providers app processes published, by authority. */
    private final ArrayMap<String, ContentProviderHolder> mPublished = new ArrayMap<>();
    private final IntentSenders mIntentSenders = new IntentSenders();
    /** The attached app processes, by package (one process per package). */
    private final Map<String, Broadcasts.Proc> mProcs = new HashMap<>();
    private final Broadcasts mBroadcasts;
    /**
     * Activity intents of pending intents waiting for their package's
     * process, which sysd starts (ADR 0104), by package.
     */
    private final Map<String, Intent> mPendingStarts = new HashMap<>();
    private AppServices mAppServices;
    private volatile android.app.INotificationManager mNotifications;

    public ActivityManagerService(Control control, Packages packages,
            ActivityTaskManagerService atm, SettingsProvider settings) {
        super(Permissions.Enforcer.INSTANCE);
        mControl = control;
        mPackages = packages;
        mAtm = atm;
        mSettings = settings;
        mBroadcasts = new Broadcasts(packages, new Broadcasts.Processes() {
            @Override
            public Broadcasts.Proc running(String packageName) {
                synchronized (mProcs) {
                    return mProcs.get(packageName);
                }
            }

            @Override
            public java.util.List<Broadcasts.Proc> all() {
                synchronized (mProcs) {
                    return new java.util.ArrayList<>(mProcs.values());
                }
            }
        });
        mIntentSenders.setTargets(new IntentSenders.Targets() {
            @Override
            public int broadcast(IntentSenders.Sender s, Intent intent, String resolvedType,
                    IIntentReceiver resultTo, String requiredPermission) {
                return mBroadcasts.send(intent, resolvedType, resultTo, 0, null, null,
                        requiredPermission != null ? new String[] {requiredPermission} : null,
                        false, s.uid, s.packageName);
            }

            @Override
            public int startActivity(IntentSenders.Sender s, Intent intent) {
                return startPendingActivity(s.packageName, intent);
            }
        });
        mCoverage = new Coverage(NAME, getClass(), IActivityManager.Stub.class);
        // The shared memory every app maps read-only in bindApplication: the
        // system features cache (SystemFeatures) and the
        // nonces of the property caches, as ActivityManagerService sets up.
        // The system server creates it once, as Android's SystemServer
        // does before the services start.
        ApplicationSharedMemory shm = ApplicationSharedMemory.create();
        ApplicationSharedMemory.setInstance(shm);
        // The SDK features the system declares (SystemFeatures, as
        // PackageManagerService.hasSystemFeature answers).
        shm.writeSystemFeaturesCache(
                new SystemFeaturesCache(SystemFeatures.declared()).getSdkFeatureVersions());
        try {
            mSharedMemoryFd = shm.getReadOnlyFileDescriptor();
        } catch (IOException e) {
            throw new RuntimeException("cannot share the application shared memory", e);
        }
    }

    public Coverage coverage() {
        return mCoverage;
    }

    /** Serves {@code p} for its authority. */
    public void addProvider(SystemProvider p) {
        mBrokerProviders.put(p.authority(), p);
    }

    /** The pending intents (ADR 0097). */
    public IntentSenders intentSenders() {
        return mIntentSenders;
    }

    // --- pending intents (ADR 0097) ---------------------------------------------

    @Override
    public IIntentSender getIntentSenderWithFeature(int type, String packageName,
            String featureId, IBinder token, String resultWho, int requestCode, Intent[] intents,
            String[] resolvedTypes, int flags, Bundle options, int userId) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, packageName);
        return mIntentSenders.get(type, packageName, uid, requestCode, intents, flags);
    }

    @Override
    public IIntentSender getIntentSender(int type, String packageName, IBinder token,
            String resultWho, int requestCode, Intent[] intents, String[] resolvedTypes,
            int flags, Bundle options, int userId) {
        return getIntentSenderWithFeature(type, packageName, null, token, resultWho,
                requestCode, intents, resolvedTypes, flags, options, userId);
    }

    @Override
    public void cancelIntentSender(IIntentSender sender) {
        mIntentSenders.cancel(sender, Binder.getCallingUid());
    }

    @Override
    public ActivityManager.PendingIntentInfo getInfoForIntentSender(IIntentSender sender) {
        return IntentSenders.info(sender);
    }

    @Override
    public Intent getIntentForIntentSender(IIntentSender sender) {
        // Android allows this to the system only (GET_INTENT_SENDER_INTENT).
        if (Binder.getCallingUid() >= android.os.Process.FIRST_APPLICATION_UID) {
            throw new SecurityException("getIntentForIntentSender needs GET_INTENT_SENDER_INTENT");
        }
        IntentSenders.Sender s = IntentSenders.of(sender);
        return s != null ? s.intent() : null;
    }

    /**
     * Whether the pending intent names its package or component (Android's
     * check; LocationManager requires it of location pending intents).
     */
    @Override
    public boolean isIntentSenderTargetedToPackage(IIntentSender sender) {
        IntentSenders.Sender s = IntentSenders.of(sender);
        Intent i = s != null ? s.intent() : null;
        return i != null && (i.getPackage() != null || i.getComponent() != null);
    }

    @Override
    public int sendIntentSender(IApplicationThread caller, IIntentSender target,
            IBinder allowlistToken, int code, Intent intent, String resolvedType,
            IIntentReceiver finishedReceiver, String requiredPermission, Bundle options) {
        IntentSenders.Sender s = IntentSenders.of(target);
        if (s == null) {
            // Another process's token: not one of ours (none exist).
            return ActivityManager.START_CANCELED;
        }
        long ident = Binder.clearCallingIdentity();
        try {
            return s.dispatch(code, intent, resolvedType, finishedReceiver, requiredPermission);
        } finally {
            Binder.restoreCallingIdentity(ident);
        }
    }

    /**
     * Starts the activity of a pending intent: in its package's running
     * process, or through sysd's start path, which starts the process; the
     * activity then gets this intent when the process attaches (ADR 0104).
     */
    int startPendingActivity(String creator, Intent intent) {
        String pkg = intent.getComponent() != null ? intent.getComponent().getPackageName()
                : intent.getPackage() != null ? intent.getPackage() : creator;
        ActivityInfo info = mPackages.resolveActivity(pkg, intent);
        ComponentName cn = info != null ? new ComponentName(info.packageName, info.name) : null;
        if (info == null) {
            Slog.w(TAG, "pending intent " + intent + " of " + creator + ": no activity");
            return ActivityManager.START_INTENT_NOT_RESOLVED;
        }
        Broadcasts.Proc p;
        synchronized (mProcs) {
            p = mProcs.get(pkg);
        }
        if (p != null) {
            try {
                mAtm.startPending(p.app, info, p.pid, p.uid, intent);
                return ActivityManager.START_SUCCESS;
            } catch (RemoteException e) {
                Slog.w(TAG, "process of " + pkg + " is gone");
            }
        }
        synchronized (mPendingStarts) {
            mPendingStarts.put(pkg, new Intent(intent).setComponent(cn));
        }
        Control.reply("start " + pkg + " " + cn.getClassName());
        return ActivityManager.START_SUCCESS;
    }

    // --- broadcasts (ADR 0104) --------------------------------------------------

    /**
     * Sends a broadcast from the system (uid 1000, package "android") to the
     * receivers that match it, as Context.sendBroadcastAsUser does in
     * Android's system server.
     */
    /**
     * Windows' proxy changed (ADR 0148): every app process reloads its
     * proxy (IApplicationThread.updateHttpProxy) and PROXY_CHANGE_ACTION
     * goes out with the new ProxyInfo, as on Android.
     */
    public void proxyChanged(android.net.ProxyInfo info) {
        java.util.List<IApplicationThread> apps = new java.util.ArrayList<>();
        synchronized (mProcs) {
            for (Broadcasts.Proc p : mProcs.values()) {
                apps.add(p.app);
            }
        }
        for (IApplicationThread app : apps) {
            try {
                app.updateHttpProxy();
            } catch (RemoteException e) {
                // The process is gone.
            }
        }
        Intent i = new Intent(android.net.Proxy.PROXY_CHANGE_ACTION);
        i.addFlags(Intent.FLAG_RECEIVER_REPLACE_PENDING);
        i.putExtra(android.net.Proxy.EXTRA_PROXY_INFO, info);
        sendSystemBroadcast(i);
    }

    public void sendSystemBroadcast(Intent intent) {
        mBroadcasts.send(intent, null, null, 0, null, null, null, false,
                android.os.Process.SYSTEM_UID, "android");
    }

    private Broadcasts.Proc procOf(IApplicationThread caller, String callerPackage, int uid) {
        synchronized (mProcs) {
            for (Broadcasts.Proc p : mProcs.values()) {
                if (caller != null && p.app.asBinder() == caller.asBinder()) {
                    return p;
                }
            }
        }
        throw new SecurityException("uid " + uid + " (" + callerPackage
                + ") is not an attached app process");
    }

    @Override
    public Intent registerReceiverWithFeature(IApplicationThread caller, String callerPackage,
            String callingFeatureId, String receiverId, IIntentReceiver receiver,
            IntentFilter filter, String requiredPermission, int userId, int flags) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, callerPackage);
        return mBroadcasts.register(procOf(caller, callerPackage, uid), receiver, filter,
                requiredPermission, flags);
    }

    @Override
    public Intent registerReceiver(IApplicationThread caller, String callerPackage,
            IIntentReceiver receiver, IntentFilter filter, String requiredPermission, int userId,
            int flags) {
        return registerReceiverWithFeature(caller, callerPackage, null, null, receiver, filter,
                requiredPermission, userId, flags);
    }

    @Override
    public void unregisterReceiver(IIntentReceiver receiver) {
        mBroadcasts.unregister(receiver);
    }

    @Override
    public int broadcastIntentWithFeature(IApplicationThread caller, String callingFeatureId,
            Intent intent, String resolvedType, IIntentReceiver resultTo, int resultCode,
            String resultData, Bundle map, String[] requiredPermissions,
            String[] excludedPermissions, String[] excludedPackages, int appOp, Bundle options,
            boolean serialized, boolean sticky, int userId) {
        int uid = Binder.getCallingUid();
        if (sticky) {
            // Sticky broadcasts need BROADCAST_STICKY and are not kept here.
            Missing.count(uid, NAME + ".broadcastIntent.sticky");
        }
        String sender = senderPackage(caller, uid);
        long ident = Binder.clearCallingIdentity();
        try {
            return mBroadcasts.send(intent, resolvedType, resultTo, resultCode, resultData, map,
                    requiredPermissions, serialized, uid, sender);
        } finally {
            Binder.restoreCallingIdentity(ident);
        }
    }

    @Override
    public int broadcastIntent(IApplicationThread caller, Intent intent, String resolvedType,
            IIntentReceiver resultTo, int resultCode, String resultData, Bundle map,
            String[] requiredPermissions, int appOp, Bundle options, boolean serialized,
            boolean sticky, int userId) {
        return broadcastIntentWithFeature(caller, null, intent, resolvedType, resultTo,
                resultCode, resultData, map, requiredPermissions, null, null, appOp, options,
                serialized, sticky, userId);
    }

    @Override
    public void finishReceiver(IBinder who, int resultCode, String resultData, Bundle map,
            boolean abortBroadcast, int flags) {
        mBroadcasts.finish(who, resultCode, resultData, map, abortBroadcast);
    }

    private String senderPackage(IApplicationThread caller, int uid) {
        if (caller != null) {
            synchronized (mProcs) {
                for (Broadcasts.Proc p : mProcs.values()) {
                    if (p.app.asBinder() == caller.asBinder()) {
                        return p.packageName;
                    }
                }
            }
        }
        return uid < android.os.Process.FIRST_APPLICATION_UID ? Packages.FRAMEWORK : null;
    }

    /** The broadcasts, for the alarm service and tests. */
    public Broadcasts broadcasts() {
        return mBroadcasts;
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
    public void attachApplication(IApplicationThread app, long startSeq) throws RemoteException {
        int uid = Binder.getCallingUid();
        int pid = Binder.getCallingPid();
        Control.Launch l = mControl.takeLaunch(startSeq);
        if (l == null || l.uid != uid) {
            // Not a process sysd started for a launch: Android kills such a
            // process; here it is refused and sysd is told.
            Slog.w(TAG, "attachApplication from pid " + pid + " uid " + uid
                    + " with unknown start sequence " + startSeq);
            Control.reply("failed " + (l != null ? l.packageName : "android")
                    + " attach without a matching launch (seq " + startSeq + ")");
            throw new SecurityException("unknown start sequence " + startSeq);
        }
        long ident = Binder.clearCallingIdentity();
        try {
            ApplicationInfo ai = mPackages.applicationInfo(l.packageName, 0);
            ComponentName cn = mPackages.resolve(l.packageName, l.activity);
            ActivityInfo target = cn != null ? mPackages.activityInfo(cn, 0) : null;
            if (ai == null || target == null) {
                String why = ai == null ? "the package cannot be read"
                        : l.activity == null ? "it has no launcher activity"
                        : "it has no activity " + l.activity;
                Control.reply("failed " + l.packageName + " " + why);
                return;
            }
            Control.reply("attached " + l.packageName + " " + pid + " " + startSeq);
            synchronized (mBinding) {
                mBinding.put(startSeq, l.packageName);
            }
            Broadcasts.Proc proc = new Broadcasts.Proc(l.packageName, app, pid, uid);
            synchronized (mProcs) {
                mProcs.put(l.packageName, proc);
            }
            app.asBinder().linkToDeath(() -> processDied(proc), 0);
            Intent started;
            synchronized (mPendingStarts) {
                started = mPendingStarts.remove(l.packageName);
            }
            if (started != null && !started.getComponent().equals(cn)) {
                started = null;
            }
            app.bindApplication(ai.processName, ai,
                    null /* sdkSandboxClientAppVolumeUuid */, null /* sdkSandboxClientAppPackage */,
                    false /* isSdkInSandbox */,
                    ProviderInfoList.fromList(mPackages.processProviders(ai,
                            PackageManager.GET_URI_PERMISSION_PATTERNS)),
                    null /* testName */, null /* profilerInfo */, null /* testArguments */,
                    null /* testWatcher */, null /* uiAutomationConnection */,
                    0 /* debugMode */, false /* enableBinderTracking */,
                    false /* trackAllocation */, false /* restrictedBackupMode */,
                    false /* persistent */,
                    DisplayManagerService.configuration(mControl.displayFor(l.packageName)),
                    CompatibilityInfo.DEFAULT_COMPATIBILITY_INFO, null /* services */,
                    new Bundle() /* coreSettings */, Build.UNKNOWN /* buildSerial */,
                    null /* autofillOptions */, null /* contentCaptureOptions */,
                    Compat.disabledFor(ai.targetSdkVersion), new long[0], new long[0],
                    false /* logChangeChecksToStatsD */,
                    null /* serializedSystemFontMap */, mSharedMemoryFd,
                    SystemClock.elapsedRealtime(), SystemClock.uptimeMillis());
            // Launched right after the bind, as with
            // expediteActivityLaunchOnColdStart: both are one-way calls to
            // the same thread, delivered in order.
            if (started != null) {
                mAtm.startPending(app, target, pid, uid, started);
            } else {
                mAtm.launch(app, target, pid, uid);
            }
            if (mAppServices != null) {
                mAppServices.attached(l.packageName, uid, pid, app);
            }
        } finally {
            Binder.restoreCallingIdentity(ident);
        }
    }

    private void processDied(Broadcasts.Proc proc) {
        synchronized (mProcs) {
            mProcs.remove(proc.packageName, proc);
        }
        mBroadcasts.processDied(proc);
    }

    /** The attached process of {@code packageName}, or null. */
    public Broadcasts.Proc process(String packageName) {
        synchronized (mProcs) {
            return mProcs.get(packageName);
        }
    }

    /** The attached processes and the services bound in them. */
    public void setAppServices(AppServices services) {
        mAppServices = services;
    }

    @Override
    public void publishService(IBinder token, IBinder bindToken, IBinder service) {
        if (mAppServices != null) {
            mAppServices.published(token, bindToken, service);
        }
    }

    @Override
    public ComponentName startService(IApplicationThread caller, Intent service,
            String resolvedType, boolean requireForeground, String callingPackage,
            String callingFeatureId, int userId) throws RemoteException {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, callingPackage);
        ComponentName cn = service == null ? null : service.getComponent();
        if (cn == null) {
            // Android requires explicit service intents since API 21.
            throw new IllegalArgumentException("Service Intent must be explicit: " + service);
        }
        if (mAppServices == null || !cn.getPackageName().equals(callingPackage)) {
            // Starting another package's service needs its process.
            Missing.count(uid, NAME + ".startService.otherPackage");
            return null;
        }
        return mAppServices.start(cn, service, uid);
    }

    @Override
    public int stopService(IApplicationThread caller, Intent service, String resolvedType,
            int userId) {
        ComponentName cn = service == null ? null : service.getComponent();
        if (cn == null || mAppServices == null) {
            return 0;
        }
        return mAppServices.stop(cn, Binder.getCallingUid());
    }

    @Override
    public boolean stopServiceToken(ComponentName className, IBinder token, int startId) {
        return mAppServices != null && mAppServices.stopToken(className, token, startId);
    }

    @Override
    public void setServiceForeground(ComponentName className, IBinder token, int id,
            android.app.Notification notification, int flags, int foregroundServiceType) {
        if (mAppServices == null || !mAppServices.isStarted(className, token)) {
            return;
        }
        // The service's notification is posted as the app's own; there is
        // no process priority to raise.
        android.app.INotificationManager nm = mNotifications;
        if (nm == null || id == 0) {
            return;
        }
        String pkg = className.getPackageName();
        try {
            if (notification != null) {
                nm.enqueueNotificationWithTag(pkg, pkg, null, id, notification, 0);
            } else if ((flags & android.app.Service.STOP_FOREGROUND_REMOVE) != 0) {
                nm.cancelNotificationWithTag(pkg, pkg, null, id, 0);
            }
        } catch (RemoteException e) {
            Slog.w(TAG, "foreground notification of " + className, e);
        }
    }

    @Override
    public int getForegroundServiceType(ComponentName className, IBinder token) {
        return 0;
    }

    /** The notification service, for foreground services' notifications. */
    public void setNotifications(android.app.INotificationManager notifications) {
        mNotifications = notifications;
    }

    @Override
    public void serviceDoneExecuting(IBinder token, int type, int startId, int res) {
        // The app finished a service callback; there is no ANR timer to stop.
    }

    @Override
    public void unbindFinished(IBinder token, IBinder bindToken) {
    }

    @Override
    public void finishAttachApplication(long startSeq, long timestampApplicationOnCreateNs) {
        // ActivityThread calls this after Application.onCreate returned
        // (handleBindApplication); sysd logs it as application_created.
        String pkg;
        synchronized (mBinding) {
            pkg = mBinding.remove(startSeq);
        }
        Slog.i(TAG, "application of start sequence " + startSeq + " created");
        if (pkg != null) {
            Control.reply("created " + pkg + " " + Binder.getCallingPid() + " " + startSeq);
        }
    }

    @Override
    public ContentProviderHolder getContentProvider(IApplicationThread caller,
            String callingPackage, String name, int userId, boolean stable) {
        if (SettingsProvider.AUTHORITY.equals(name)) {
            return mSettings.holder();
        }
        SystemProvider p = mBrokerProviders.get(name);
        if (p != null) {
            return p.holder();
        }
        // A provider an app process published (its own process asks its
        // local copy first; another package gets the published binder).
        synchronized (mPublished) {
            return mPublished.get(name);
        }
    }

    @Override
    public void publishContentProviders(IApplicationThread caller,
            List<ContentProviderHolder> providers) {
        if (providers == null) {
            return;
        }
        synchronized (mPublished) {
            for (ContentProviderHolder h : providers) {
                if (h == null || h.info == null || h.info.authority == null) {
                    continue;
                }
                for (String a : h.info.authority.split(";")) {
                    mPublished.put(a, h);
                }
            }
        }
    }

    @Override
    public boolean refContentProvider(IBinder connection, int stableDelta, int unstableDelta) {
        // Provider connections are not counted: the settings provider lives
        // as long as the system server.
        return true;
    }

    @Override
    public void removeContentProvider(IBinder connection, boolean stable) {
    }

    @Override
    public int checkPermission(String permission, int pid, int uid) {
        return Permissions.check(permission, uid);
    }
    @Override
    public int checkPermissionForDevice(String permission, int pid, int uid, int deviceId) {
        // One device (the default device): the same answer.
        return Permissions.check(permission, uid);
    }

    @Override
    public void handleApplicationCrash(IBinder app,
            ApplicationErrorReport.ParcelableCrashInfo crashInfo) {
        // Android's system server shows the crash dialog and kills the
        // process; the app's KillApplicationHandler ends it after this call
        // returns, and sysd reports the exit.
        Slog.e(TAG, "crash of pid " + Binder.getCallingPid() + ": "
                + (crashInfo != null ? crashInfo.exceptionClassName + ": "
                        + crashInfo.exceptionMessage : ""));
    }

    @Override
    public boolean handleApplicationWtf(IBinder app, String tag, boolean system,
            ApplicationErrorReport.ParcelableCrashInfo crashInfo, int immediateCallerPid) {
        Slog.w(TAG, "wtf from pid " + Binder.getCallingPid() + " (" + tag + "): "
                + (crashInfo != null ? crashInfo.exceptionMessage : ""));
        // Not fatal (Android's default unless the debug setting says so).
        return false;
    }

    @Override
    public int getCurrentUserId() {
        return Packages.USER;
    }

    @Override
    public void setRenderThread(int tid) {
        // Scheduling priority of the render thread: Windows schedules it.
    }
}
