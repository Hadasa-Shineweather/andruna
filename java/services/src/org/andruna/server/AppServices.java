package org.andruna.server;

import android.app.ActivityManager;
import android.app.IApplicationThread;
import android.app.IServiceConnection;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.content.res.CompatibilityInfo;
import android.os.Binder;
import android.os.IBinder;
import android.os.RemoteException;
import android.util.Slog;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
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
 *
 * <p>An app may also start and bind its own services, as ActiveServices
 * does within one process: a service is one instance however it was
 * started or bound. A start creates it once (scheduleCreateService) and
 * delivers its intent (scheduleServiceArgs) with a new start id; a bind
 * with {@code BIND_AUTO_CREATE} creates it, each distinct intent is bound
 * once (scheduleBindService) and its binder goes to every connection of
 * that intent ({@code IServiceConnection.connected}). The last connection
 * of an intent unbinds it (onUnbind; onRebind when it returned true). The
 * service is destroyed when it is neither started (stopService, stopSelf)
 * nor bound with {@code BIND_AUTO_CREATE}. Services live as long as their
 * process.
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

    /** One binding of a service by the system: its record token, the bind token, the intent. */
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

    /** A service an app started or bound in its own process (ServiceRecord). */
    static final class Instance {
        final IBinder token = new Binder();
        final ComponentName component;
        final ServiceInfo info;
        final Process process;
        boolean created;
        boolean started;
        int lastStartId;
        /** The bound intents, by filter equality (IntentBindRecord). */
        final Map<Intent.FilterComparison, IntentBind> binds = new HashMap<>();

        Instance(ComponentName component, ServiceInfo info, Process process) {
            this.component = component;
            this.info = info;
            this.process = process;
        }

        boolean autoCreateBound() {
            for (IntentBind b : binds.values()) {
                for (Connection c : b.connections) {
                    if ((c.flags & Context.BIND_AUTO_CREATE) != 0) {
                        return true;
                    }
                }
            }
            return false;
        }
    }

    /** One bound intent of a service and its connections (IntentBindRecord). */
    static final class IntentBind {
        final IBinder bindToken = new Binder();
        final Intent intent;
        final List<Connection> connections = new ArrayList<>();
        IBinder binder;
        boolean received;
        boolean requested;
        boolean hasBound;
        boolean doRebind;

        IntentBind(Intent intent) {
            this.intent = intent;
        }
    }

    /** One app connection to a bound intent (ConnectionRecord). */
    static final class Connection {
        final IServiceConnection conn;
        final IntentBind bind;
        final Instance instance;
        final long flags;

        Connection(IServiceConnection conn, IntentBind bind, Instance instance, long flags) {
            this.conn = conn;
            this.bind = bind;
            this.instance = instance;
            this.flags = flags;
        }
    }

    /** A call to the app's thread, made outside the lock. */
    private interface Call {
        void run() throws RemoteException;
    }

    private final Packages mPackages;
    private final Map<String, Process> mProcesses = new HashMap<>();
    private final Map<IBinder, Binding> mBindings = new HashMap<>();
    private final Map<ComponentName, Instance> mInstances = new HashMap<>();
    /** The app connections, by the connection's binder. */
    private final Map<IBinder, List<Connection>> mConnections = new HashMap<>();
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
            mInstances.values().removeIf(i -> i.process == p);
            for (List<Connection> l : mConnections.values()) {
                l.removeIf(c -> c.instance.process == p);
            }
            mConnections.values().removeIf(List::isEmpty);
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

    // --- services apps start and bind in their own process -----------------------

    /** The instance of {@code component} in {@code p}, made when there is none. Locked. */
    private Instance instanceFor(ComponentName component, ServiceInfo info, Process p) {
        Instance inst = mInstances.get(component);
        if (inst == null || inst.process != p) {
            inst = new Instance(component, info, p);
            mInstances.put(component, inst);
        }
        return inst;
    }

    /** Runs the calls on the app's thread as the system, in order. */
    private void call(ComponentName component, List<Call> calls) {
        if (calls.isEmpty()) {
            return;
        }
        long ident = Binder.clearCallingIdentity();
        try {
            for (Call c : calls) {
                c.run();
            }
        } catch (RemoteException e) {
            Slog.w(TAG, "the process of " + component + " is gone", e);
        } finally {
            Binder.restoreCallingIdentity(ident);
        }
    }

    /**
     * Creates {@code inst} when it is not created yet; then binds each of
     * its intents that has connections and is not bound
     * (requestServiceBindingsLocked). Locked; the calls go to {@code out}.
     */
    private void bringUp(Instance inst, List<Call> out) {
        if (!inst.created) {
            inst.created = true;
            out.add(() -> inst.process.thread.scheduleCreateService(inst.token, inst.info,
                    CompatibilityInfo.DEFAULT_COMPATIBILITY_INFO,
                    ActivityManager.PROCESS_STATE_SERVICE));
        }
        for (IntentBind b : inst.binds.values()) {
            requestBind(inst, b, false, out);
        }
    }

    /** Asks the service to bind {@code b} (requestServiceBindingLocked). Locked. */
    private void requestBind(Instance inst, IntentBind b, boolean rebind, List<Call> out) {
        if (!inst.created || b.connections.isEmpty() || (b.requested && !rebind)) {
            return;
        }
        long seq = ++mBindSeq;
        out.add(() -> inst.process.thread.scheduleBindService(inst.token, b.bindToken, b.intent,
                rebind, ActivityManager.PROCESS_STATE_SERVICE, seq));
        if (!rebind) {
            b.requested = true;
        }
        b.hasBound = true;
        b.doRebind = false;
    }

    /**
     * Destroys {@code inst} when it is neither started nor bound with
     * BIND_AUTO_CREATE (bringDownServiceIfNeededLocked): its other
     * connections learn the binding died, its bound intents are unbound and
     * the service is stopped. Locked.
     */
    private void bringDownIfNeeded(Instance inst, List<Call> out) {
        if (inst.started || inst.autoCreateBound() || mInstances.get(inst.component) != inst) {
            return;
        }
        mInstances.remove(inst.component);
        for (IntentBind b : inst.binds.values()) {
            for (Connection c : b.connections) {
                List<Connection> l = mConnections.get(c.conn.asBinder());
                if (l != null) {
                    l.remove(c);
                    if (l.isEmpty()) {
                        mConnections.remove(c.conn.asBinder());
                    }
                }
                if (inst.created) {
                    out.add(() -> c.conn.connected(inst.component, null, null, true /* dead */));
                }
            }
            if (inst.created && b.hasBound) {
                out.add(() -> inst.process.thread.scheduleUnbindService(inst.token, b.bindToken,
                        b.intent));
            }
        }
        if (inst.created) {
            out.add(() -> inst.process.thread.scheduleStopService(inst.token));
        }
    }

    /**
     * Starts {@code component} of the caller's own running process (an
     * app's startService), creating it on its first start. The component,
     * or null when the caller has no attached process or no such service.
     */
    public ComponentName start(ComponentName component, Intent intent, int callerUid) {
        Process p = process(component.getPackageName());
        ServiceInfo info = mPackages.serviceInfo(component, 0);
        if (p == null || info == null || p.uid != callerUid) {
            return null;
        }
        List<Call> calls = new ArrayList<>();
        Intent args = new Intent(intent).setComponent(component);
        synchronized (this) {
            Instance inst = instanceFor(component, info, p);
            bringUp(inst, calls);
            inst.started = true;
            int startId = ++inst.lastStartId;
            calls.add(() -> p.thread.scheduleServiceArgs(inst.token,
                    new android.content.pm.ParceledListSlice<>(java.util.List.of(
                            new android.app.ServiceStartArgs(false, startId, 0, args)))));
        }
        call(component, calls);
        return component;
    }

    /** Stops the started {@code component} of the caller's package: 1 when it ran. */
    public int stop(ComponentName component, int callerUid) {
        List<Call> calls = new ArrayList<>();
        synchronized (this) {
            Instance inst = mInstances.get(component);
            if (inst == null || !inst.started || inst.process.uid != callerUid) {
                return 0;
            }
            inst.started = false;
            bringDownIfNeeded(inst, calls);
        }
        call(component, calls);
        return 1;
    }

    /**
     * A service's stopSelf: stops it when {@code token} is its record and
     * {@code startId} is negative or its last start id.
     */
    public boolean stopToken(ComponentName component, IBinder token, int startId) {
        List<Call> calls = new ArrayList<>();
        synchronized (this) {
            Instance inst = mInstances.get(component);
            if (inst == null || !inst.started || inst.token != token
                    || inst.process.uid != Binder.getCallingUid()
                    || (startId >= 0 && startId != inst.lastStartId)) {
                return false;
            }
            inst.started = false;
            bringDownIfNeeded(inst, calls);
        }
        call(component, calls);
        return true;
    }

    /** Whether {@code token} is the record of a started service of the caller. */
    public synchronized boolean isStarted(ComponentName component, IBinder token) {
        Instance inst = mInstances.get(component);
        return inst != null && inst.started && inst.token == token
                && inst.process.uid == Binder.getCallingUid();
    }

    /**
     * Binds {@code component} of the caller's own running process for
     * {@code conn} (an app's bindService): 1 when the binding is made (the
     * connection gets the binder when the service publishes it), 0 when the
     * caller has no attached process or no such enabled service.
     */
    public int bindApp(ComponentName component, Intent intent, IServiceConnection conn,
            long flags, int callerUid) {
        Process p = process(component.getPackageName());
        ServiceInfo info = mPackages.serviceInfo(component, 0);
        if (p == null || info == null || p.uid != callerUid) {
            return 0;
        }
        List<Call> calls = new ArrayList<>();
        synchronized (this) {
            Instance inst = instanceFor(component, info, p);
            Intent bound = new Intent(intent).setComponent(component);
            IntentBind b = inst.binds.computeIfAbsent(new Intent.FilterComparison(bound),
                    k -> new IntentBind(bound));
            Connection c = new Connection(conn, b, inst, flags);
            b.connections.add(c);
            mConnections.computeIfAbsent(conn.asBinder(), k -> new ArrayList<>()).add(c);
            if ((flags & Context.BIND_AUTO_CREATE) != 0) {
                bringUp(inst, calls);
            }
            if (inst.created && b.received) {
                // Bound before: the binder the service published goes to the
                // new connection; onRebind when onUnbind asked for it.
                IBinder binder = b.binder;
                calls.add(() -> conn.connected(component, binder, null, false));
                if (b.connections.size() == 1 && b.doRebind) {
                    requestBind(inst, b, true, calls);
                }
            } else {
                requestBind(inst, b, false, calls);
            }
        }
        call(component, calls);
        return 1;
    }

    /**
     * An app's unbindService: the connection's bindings go; an intent
     * without connections is unbound and a service nothing keeps is
     * destroyed. False when {@code conn} has no binding of the caller.
     */
    public boolean unbindApp(IServiceConnection conn, int callerUid) {
        List<Call> calls = new ArrayList<>();
        ComponentName component = null;
        synchronized (this) {
            List<Connection> l = mConnections.get(conn.asBinder());
            if (l == null || l.isEmpty() || l.get(0).instance.process.uid != callerUid) {
                return false;
            }
            mConnections.remove(conn.asBinder());
            for (Connection c : l) {
                Instance inst = c.instance;
                IntentBind b = c.bind;
                component = inst.component;
                b.connections.remove(c);
                if (b.connections.isEmpty() && b.hasBound && inst.created) {
                    b.hasBound = false;
                    b.doRebind = false;
                    calls.add(() -> inst.process.thread.scheduleUnbindService(inst.token,
                            b.bindToken, b.intent));
                }
                if ((c.flags & Context.BIND_AUTO_CREATE) != 0) {
                    bringDownIfNeeded(inst, calls);
                } else if (!inst.created && !inst.started && !hasConnections(inst)
                        && mInstances.get(inst.component) == inst) {
                    // Never created, and nothing waits for it any more.
                    mInstances.remove(inst.component);
                }
            }
        }
        call(component, calls);
        return true;
    }

    private static boolean hasConnections(Instance inst) {
        for (IntentBind b : inst.binds.values()) {
            if (!b.connections.isEmpty()) {
                return true;
            }
        }
        return false;
    }

    /** The app's unbindFinished: onUnbind returned true, so a later bind calls onRebind. */
    public synchronized void unbindFinished(IBinder token, IBinder bindToken) {
        for (Instance inst : mInstances.values()) {
            if (inst.token != token || inst.process.uid != Binder.getCallingUid()) {
                continue;
            }
            for (IntentBind b : inst.binds.values()) {
                if (b.bindToken == bindToken && b.connections.isEmpty()) {
                    b.doRebind = true;
                }
            }
        }
    }

    /** Whether the process {@code pid} runs a started or bound service. */
    public synchronized boolean hasServices(int pid) {
        for (Instance inst : mInstances.values()) {
            if (inst.process.pid == pid && inst.created) {
                return true;
            }
        }
        for (Binding b : mBindings.values()) {
            if (b.process.pid == pid) {
                return true;
            }
        }
        return false;
    }

    /** The app's publishService: the service's binder for a binding. */
    void published(IBinder token, IBinder bindToken, IBinder service) {
        Binding b;
        List<Call> calls = new ArrayList<>();
        ComponentName component = null;
        synchronized (this) {
            b = mBindings.get(token);
            if (b == null) {
                for (Instance inst : mInstances.values()) {
                    if (inst.token != token || inst.process.uid != Binder.getCallingUid()) {
                        continue;
                    }
                    for (IntentBind ib : inst.binds.values()) {
                        if (ib.bindToken != bindToken) {
                            continue;
                        }
                        ib.binder = service;
                        ib.received = true;
                        component = inst.component;
                        for (Connection c : ib.connections) {
                            final ComponentName cn = inst.component;
                            calls.add(() -> c.conn.connected(cn, service, null, false));
                        }
                    }
                }
            }
        }
        if (b == null) {
            if (component == null) {
                Slog.w(TAG, "publishService for an unknown binding");
                return;
            }
            call(component, calls);
            return;
        }
        if (b.bindToken != bindToken || b.process.uid != Binder.getCallingUid()) {
            Slog.w(TAG, "publishService for an unknown binding");
            return;
        }
        b.onBound.accept(service);
    }
}
