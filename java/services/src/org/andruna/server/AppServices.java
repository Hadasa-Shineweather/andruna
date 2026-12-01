package org.andruna.server;

import android.app.ActivityManager;
import android.app.IApplicationThread;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.content.res.CompatibilityInfo;
import android.os.Binder;
import android.os.IBinder;
import android.os.RemoteException;
import android.util.Slog;

import java.util.HashMap;
import java.util.Map;
import java.util.function.Consumer;

/**
 * The attached app processes and the services the system binds in them,
 * as ActiveServices does for a bind from the system: the app's thread
 * creates the service (scheduleCreateService) and binds it
 * (scheduleBindService); the app answers with publishService, and the
 * binder goes to the one waiting for it. Unbinding unbinds and stops the
 * service. Only services of processes that are attached are bound: no
 * process is started for a service yet.
 */
public final class AppServices {
    private static final String TAG = "AndrunaAppServices";

    /** An attached app process. */
    public static final class Process {
        public final String packageName;
        public final int uid;
        public final int pid;
        public final IApplicationThread thread;

        Process(String packageName, int uid, int pid, IApplicationThread thread) {
            this.packageName = packageName;
            this.uid = uid;
            this.pid = pid;
            this.thread = thread;
        }
    }

    /** One binding of a service: its record token, the bind token, the intent. */
    public static final class Binding {
        public final IBinder token = new Binder();
        public final IBinder bindToken = new Binder();
        public final Intent intent;
        public final Process process;
        final Consumer<IBinder> onBound;

        Binding(Intent intent, Process process, Consumer<IBinder> onBound) {
            this.intent = intent;
            this.process = process;
            this.onBound = onBound;
        }
    }

    private final Packages mPackages;
    private final Map<String, Process> mProcesses = new HashMap<>();
    private final Map<IBinder, Binding> mBindings = new HashMap<>();
    private final java.util.List<Consumer<Process>> mAttachListeners =
            new java.util.ArrayList<>();
    private long mBindSeq;

    public AppServices(Packages packages) {
        mPackages = packages;
    }

    /** Called when {@code r} attaches or one of its processes ends. */
    public synchronized void addAttachListener(Consumer<Process> listener) {
        mAttachListeners.add(listener);
    }

    /** An app process attached (ActivityManagerService.attachApplication). */
    public void attached(String packageName, int uid, int pid, IApplicationThread thread) {
        Process p = new Process(packageName, uid, pid, thread);
        java.util.List<Consumer<Process>> listeners;
        synchronized (this) {
            mProcesses.put(packageName, p);
            listeners = new java.util.ArrayList<>(mAttachListeners);
        }
        try {
            thread.asBinder().linkToDeath(() -> died(p), 0);
        } catch (RemoteException e) {
            died(p);
            return;
        }
        for (Consumer<Process> l : listeners) {
            l.accept(p);
        }
    }

    private void died(Process p) {
        synchronized (this) {
            if (mProcesses.get(p.packageName) == p) {
                mProcesses.remove(p.packageName);
            }
            mBindings.values().removeIf(b -> b.process == p);
        }
    }

    /** The running process of {@code packageName}, or null. */
    public synchronized Process process(String packageName) {
        return mProcesses.get(packageName);
    }

    /**
     * Binds {@code component} in its package's running process;
     * {@code onBound} gets the service's binder (or null when its onBind
     * returned none). Null when the process does not run or the service
     * does not exist.
     */
    public Binding bind(ComponentName component, Intent intent, Consumer<IBinder> onBound)
            throws RemoteException {
        Process p = process(component.getPackageName());
        ServiceInfo info = mPackages.serviceInfo(component, 0);
        if (p == null || info == null) {
            return null;
        }
        Binding b = new Binding(new Intent(intent).setComponent(component), p, onBound);
        long seq;
        synchronized (this) {
            mBindings.put(b.token, b);
            seq = ++mBindSeq;
        }
        long ident = Binder.clearCallingIdentity();
        try {
            p.thread.scheduleCreateService(b.token, info,
                    CompatibilityInfo.DEFAULT_COMPATIBILITY_INFO,
                    ActivityManager.PROCESS_STATE_SERVICE);
            p.thread.scheduleBindService(b.token, b.bindToken, b.intent, false /* rebind */,
                    ActivityManager.PROCESS_STATE_SERVICE, seq);
        } finally {
            Binder.restoreCallingIdentity(ident);
        }
        return b;
    }

    /** Unbinds and stops the service of {@code b}. */
    public void unbind(Binding b) {
        synchronized (this) {
            if (mBindings.remove(b.token) == null) {
                return;
            }
        }
        long ident = Binder.clearCallingIdentity();
        try {
            b.process.thread.scheduleUnbindService(b.token, b.bindToken, b.intent);
            b.process.thread.scheduleStopService(b.token);
        } catch (RemoteException e) {
            Slog.w(TAG, "the process of " + b.intent.getComponent() + " is gone", e);
        } finally {
            Binder.restoreCallingIdentity(ident);
        }
    }

    /** The app's publishService: the service's binder for a binding. */
    void published(IBinder token, IBinder bindToken, IBinder service) {
        Binding b;
        synchronized (this) {
            b = mBindings.get(token);
        }
        if (b == null || b.bindToken != bindToken
                || b.process.uid != Binder.getCallingUid()) {
            Slog.w(TAG, "publishService for an unknown binding");
            return;
        }
        b.onBound.accept(service);
    }
}
