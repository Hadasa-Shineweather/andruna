package org.andruna.server;

import android.app.ActivityManager;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.os.Binder;
import android.os.Build;
import android.os.IBinder;
import android.os.Parcel;
import android.os.Process;
import android.util.Slog;

import java.io.FileDescriptor;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.IntUnaryOperator;

/**
 * {@code sensorservice} (ADR 0167): Android's sensor service on the PC's
 * sensors, which sysd reads from Windows. It speaks the native
 * {@code ISensorServer} and {@code ISensorEventConnection} interfaces
 * (frameworks/native/libs/sensor) that SensorManager's natives call: the
 * sensor list as flattened {@code Sensor}s, one connection per event
 * queue, and its event channel (Android's BitTube) as a descriptor.
 *
 * <p>sysd owns the sensors; app processes and this server never open
 * them. Each connection is a connection in sysd ({@code SENSOR} calls on
 * the broker channel), whose event channel sysd writes the app's events
 * to directly. As Android's sensor service:
 * <ul>
 * <li>a sensor that needs a permission ({@code ACTIVITY_RECOGNITION} for
 * the step counter, apps targeting API 29 or later) cannot be enabled
 * without it ({@code BAD_VALUE});</li>
 * <li>an app targeting API 31 or later without
 * {@code HIGH_SAMPLING_RATE_SENSORS} gets the accelerometer, gyroscope
 * and magnetometer at 200 Hz at most;</li>
 * <li>an app with no visible activity and no foreground service gets no
 * events (its sensors stop in Windows when no other app uses them);</li>
 * <li>a connection ends when its app releases it or its process dies.</li>
 * </ul>
 * Direct channels, data injection and dynamic sensors are not offered.
 */
public final class SensorService extends Binder {
    private static final String TAG = "AndrunaSensors";
    public static final String NAME = "sensorservice";
    static final String DESCRIPTOR = "android.gui.SensorServer";
    static final String CONNECTION = "android.gui.SensorEventConnection";

    // ISensorServer transactions (frameworks/native/libs/sensor/ISensorServer.cpp).
    static final int GET_SENSOR_LIST = FIRST_CALL_TRANSACTION;
    static final int CREATE_SENSOR_EVENT_CONNECTION = FIRST_CALL_TRANSACTION + 1;
    static final int ENABLE_DATA_INJECTION = FIRST_CALL_TRANSACTION + 2;
    static final int GET_DYNAMIC_SENSOR_LIST = FIRST_CALL_TRANSACTION + 3;
    static final int CREATE_SENSOR_DIRECT_CONNECTION = FIRST_CALL_TRANSACTION + 4;
    static final int SET_OPERATION_PARAMETER = FIRST_CALL_TRANSACTION + 5;
    static final int GET_RUNTIME_SENSOR_LIST = FIRST_CALL_TRANSACTION + 6;
    static final int ENABLE_REPLAY_DATA_INJECTION = FIRST_CALL_TRANSACTION + 7;
    static final int ENABLE_HAL_BYPASS_REPLAY_DATA_INJECTION = FIRST_CALL_TRANSACTION + 8;
    static final int REGISTER_CLIENT_LISTENER = FIRST_CALL_TRANSACTION + 9;
    // ISensorEventConnection transactions.
    static final int GET_SENSOR_CHANNEL = FIRST_CALL_TRANSACTION;
    static final int ENABLE_DISABLE = FIRST_CALL_TRANSACTION + 1;
    static final int SET_EVENT_RATE = FIRST_CALL_TRANSACTION + 2;
    static final int FLUSH_SENSOR = FIRST_CALL_TRANSACTION + 3;
    static final int CONFIGURE_CHANNEL = FIRST_CALL_TRANSACTION + 4;
    static final int DESTROY = FIRST_CALL_TRANSACTION + 5;

    // status_t values.
    static final int NO_ERROR = 0;
    static final int BAD_VALUE = -22;
    static final int NO_INIT = -19;
    static final int INVALID_OPERATION = -38;

    static final String HIGH_SAMPLING_RATE = "android.permission.HIGH_SAMPLING_RATE_SENSORS";
    /** SensorService's capped sampling period (200 Hz). */
    static final int CAPPED_PERIOD_US = 5000;

    /** Linux's {@code O_PATH} (not in {@code OsConstants}). */
    private static final int O_PATH = 010000000;

    private final Control mControl;
    private final Packages mPackages;
    private final AtomicInteger mNextConn = new AtomicInteger(1);
    private final Map<Integer, Connection> mConns = new HashMap<>();
    private volatile List<SensorWire.Info> mSensors;
    private volatile IntUnaryOperator mProcessState;
    private Thread mWatcher;

    SensorService(Control control, Packages packages) {
        mControl = control;
        mPackages = packages;
    }

    /** The process state of a pid (ActivityManagerService.processState). */
    void setProcessStates(IntUnaryOperator processState) {
        mProcessState = processState;
    }

    // --- sysd ----------------------------------------------------------------

    /** How long the first request waits for sysd's broker channel. */
    private static final long BROKER_WAIT_MS = 2_000;

    /** No broker channel: a system without sysd's services (tests), so no sensors. */
    private static final int NO_BROKER = Integer.MIN_VALUE;

    private SensorWire.Response ask(int uid, String pkg, int op, byte[] request) {
        SensorWire.Response failed = new SensorWire.Response();
        failed.status = SensorWire.EIO;
        Broker b = Broker.get(BROKER_WAIT_MS);
        if (b == null) {
            failed.status = NO_BROKER;
            return failed;
        }
        BrokerCodec.Message call = BrokerCodec.call(BrokerCodec.SENSOR,
                new BrokerCodec.Caller(uid, pkg));
        call.data = request;
        try {
            BrokerCodec.Message reply = b.call(call, Broker.CALL_TIMEOUT_MS);
            if (reply.kind != BrokerCodec.SENSOR_REPLY) {
                return failed;
            }
            return SensorWire.decode(op, reply.data);
        } catch (IOException | RuntimeException | SensorWire.MalformedException e) {
            Slog.w(TAG, "sensor request " + op + " failed: " + e.getMessage());
            return failed;
        }
    }

    /** The PC's sensors (asked once; none when sysd cannot be asked). */
    List<SensorWire.Info> sensors() {
        List<SensorWire.Info> s = mSensors;
        if (s == null) {
            SensorWire.Response r = ask(Process.SYSTEM_UID, "android", SensorWire.OP_LIST,
                    SensorWire.list());
            if (r.status == NO_BROKER) {
                // Without sysd there is no sensor to read, now or later.
                Slog.i(TAG, "no broker channel: no sensors");
                s = new ArrayList<>();
                mSensors = s;
                return s;
            }
            if (r.status != 0) {
                return new ArrayList<>();
            }
            s = r.sensors;
            mSensors = s;
            Slog.i(TAG, s.size() + " sensors");
        }
        return s;
    }

    private SensorWire.Info sensor(int handle) {
        for (SensorWire.Info s : sensors()) {
            if (s.handle == handle) {
                return s;
            }
        }
        return null;
    }

    // --- Android's rules ---------------------------------------------------------

    private int targetSdk(int uid) {
        if (uid < Process.FIRST_APPLICATION_UID) {
            return Build.VERSION.SDK_INT;
        }
        int t = Integer.MAX_VALUE;
        for (Control.Pkg p : mControl.packagesForUid(uid)) {
            ApplicationInfo ai = mPackages.applicationInfo(p.name, 0);
            if (ai != null) {
                t = Math.min(t, ai.targetSdkVersion);
            }
        }
        return t == Integer.MAX_VALUE ? Build.VERSION.SDK_INT : t;
    }

    private static boolean holds(String permission, int uid) {
        return Permissions.check(permission, uid) == PackageManager.PERMISSION_GRANTED;
    }

    /** Whether {@code uid} may use {@code s} (SensorService::canAccessSensor). */
    boolean canAccess(SensorWire.Info s, int uid) {
        if (s.permission.isEmpty()) {
            return true;
        }
        // Activity recognition became a runtime permission in API 29; older
        // apps keep the step counter (Android grants them its app op).
        if ("android.permission.ACTIVITY_RECOGNITION".equals(s.permission)
                && targetSdk(uid) < Build.VERSION_CODES.Q) {
            return true;
        }
        return holds(s.permission, uid);
    }

    /** Whether rates of {@code uid} are capped at 200 Hz (isRateCappedBasedOnPermission). */
    boolean rateCapped(int uid) {
        return targetSdk(uid) >= Build.VERSION_CODES.S && !holds(HIGH_SAMPLING_RATE, uid);
    }

    static boolean inCappedSet(int type) {
        return type == 1 || type == 35 || type == 4 || type == 16 || type == 2 || type == 14;
    }

    /** An app is active while it has a visible activity or a foreground service. */
    private boolean active(int pid) {
        IntUnaryOperator ps = mProcessState;
        if (ps == null) {
            return true;
        }
        int st = ps.applyAsInt(pid);
        return st >= 0 && st <= ActivityManager.PROCESS_STATE_IMPORTANT_FOREGROUND;
    }

    // --- the sensor list ---------------------------------------------------------

    static String stringType(int type) {
        switch (type) {
            case 1: return "android.sensor.accelerometer";
            case 2: return "android.sensor.magnetic_field";
            case 4: return "android.sensor.gyroscope";
            case 5: return "android.sensor.light";
            case 11: return "android.sensor.rotation_vector";
            case 15: return "android.sensor.game_rotation_vector";
            case 19: return "android.sensor.step_counter";
            case 36: return "android.sensor.hinge_angle";
            default: return "";
        }
    }

    private static void string8(ByteBuffer b, String s) {
        byte[] u = s.getBytes(StandardCharsets.UTF_8);
        b.putInt(u.length);
        b.put(u);
        for (int i = u.length; i % 4 != 0; i++) {
            b.put((byte) 0);
        }
    }

    /**
     * {@code s} flattened as Sensor::flatten writes it, then padded to 4
     * bytes as Parcel::write(Flattenable) does; the flattened length.
     */
    static int flatten(ByteBuffer b, SensorWire.Info s, boolean capped) {
        int start = b.position();
        string8(b, s.name);
        string8(b, s.vendor);
        b.putInt(s.version);
        b.putInt(s.handle);
        b.putInt(s.type);
        b.putFloat(0f); // minValue
        b.putFloat(s.maxRange);
        b.putFloat(s.resolution);
        b.putFloat(s.powerMa);
        int minDelay = s.minDelayUs;
        if (capped && inCappedSet(s.type) && minDelay < CAPPED_PERIOD_US) {
            minDelay = CAPPED_PERIOD_US;
        }
        b.putInt(minDelay);
        b.putInt(0); // fifoReservedEventCount
        b.putInt(s.fifoMax);
        string8(b, stringType(s.type));
        string8(b, s.permission);
        b.put((byte) (s.permission.isEmpty() ? 0 : 1)); // requiredPermissionRuntime
        b.putInt(-1); // requiredAppOp
        b.putInt(s.maxDelayUs);
        b.putInt(s.flags);
        b.putLong(0L); // uuid
        b.putLong(0L);
        b.putInt(0); // id: not supported
        int len = b.position() - start;
        while ((b.position() - start) % 4 != 0) {
            b.put((byte) 0);
        }
        return len;
    }

    /** The reply of GET_SENSOR_LIST: the count, then each Sensor as a Flattenable. */
    static byte[] sensorList(List<SensorWire.Info> sensors, boolean capped) {
        ByteBuffer b = ByteBuffer.allocate(4 + sensors.size() * 512).order(ByteOrder.LITTLE_ENDIAN);
        b.putInt(sensors.size());
        for (SensorWire.Info s : sensors) {
            int at = b.position();
            b.putInt(0); // flattened size, below
            b.putInt(0); // fd count
            int len = flatten(b, s, capped);
            b.putInt(at, len);
        }
        byte[] out = new byte[b.position()];
        b.flip();
        b.get(out);
        return out;
    }

    private static void appendRaw(Parcel reply, byte[] bytes) {
        Parcel p = Parcel.obtain();
        try {
            p.unmarshall(bytes, 0, bytes.length);
            reply.appendFrom(p, 0, bytes.length);
        } finally {
            p.recycle();
        }
    }

    // --- ISensorServer -------------------------------------------------------------

    @Override
    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) {
        switch (code) {
            case GET_SENSOR_LIST: {
                data.enforceInterface(DESCRIPTOR);
                appendRaw(reply, sensorList(sensors(), rateCapped(getCallingUid())));
                return true;
            }
            case GET_DYNAMIC_SENSOR_LIST:
            case GET_RUNTIME_SENSOR_LIST:
                // No dynamic sensors, and no virtual devices.
                data.enforceInterface(DESCRIPTOR);
                reply.writeInt(0);
                return true;
            case CREATE_SENSOR_EVENT_CONNECTION: {
                data.enforceInterface(DESCRIPTOR);
                data.readString8(); // the client's name
                data.readInt(); // mode: normal (data injection is not offered)
                // An app's package, or "android" for the system's own
                // processes; an app with no package gets no connection.
                int uid = getCallingUid();
                String pkg = "android";
                if (uid >= Process.FIRST_APPLICATION_UID) {
                    List<Control.Pkg> pkgs = mControl.packagesForUid(uid);
                    if (pkgs.isEmpty()) {
                        reply.writeStrongBinder(null);
                        return true;
                    }
                    pkg = pkgs.get(0).name;
                }
                reply.writeStrongBinder(connect(uid, getCallingPid(), pkg));
                return true;
            }
            case ENABLE_DATA_INJECTION:
            case ENABLE_REPLAY_DATA_INJECTION:
            case ENABLE_HAL_BYPASS_REPLAY_DATA_INJECTION:
                data.enforceInterface(DESCRIPTOR);
                reply.writeInt(0);
                return true;
            case CREATE_SENSOR_DIRECT_CONNECTION:
                data.enforceInterface(DESCRIPTOR);
                reply.writeStrongBinder(null);
                return true;
            case SET_OPERATION_PARAMETER:
                data.enforceInterface(DESCRIPTOR);
                reply.writeInt(INVALID_OPERATION);
                return true;
            case REGISTER_CLIENT_LISTENER:
                // Sensor service client listeners (virtual devices): none.
                data.enforceInterface(DESCRIPTOR);
                return true;
            default:
                return false;
        }
    }

    private Connection connect(int uid, int pid, String pkg) {
        Connection c = new Connection(mNextConn.getAndIncrement(), uid, pid, pkg);
        synchronized (mConns) {
            mConns.put(c.mId, c);
        }
        return c;
    }

    /** Ends the connections of a process that died. */
    void processDied(int pid) {
        List<Connection> gone = new ArrayList<>();
        synchronized (mConns) {
            for (Connection c : mConns.values()) {
                if (c.mPid == pid) {
                    gone.add(c);
                }
            }
        }
        for (Connection c : gone) {
            c.destroy();
        }
    }

    /** Follows the apps' visibility while any connection has a sensor enabled. */
    private void watch() {
        synchronized (this) {
            if (mWatcher != null) {
                return;
            }
            mWatcher = new Thread(this::watchLoop, "andruna-sensors");
            mWatcher.setDaemon(true);
            mWatcher.start();
        }
    }

    private void watchLoop() {
        while (true) {
            List<Connection> conns;
            synchronized (mConns) {
                conns = new ArrayList<>(mConns.values());
            }
            for (Connection c : conns) {
                c.updateActive();
            }
            try {
                Thread.sleep(500);
            } catch (InterruptedException e) {
                return;
            }
        }
    }

    /** One SensorEventQueue of an app. */
    final class Connection extends Binder {
        final int mId;
        final int mUid;
        final int mPid;
        final String mPackage;
        private boolean mOpened;
        private boolean mDestroyed;
        private long mHandle;
        private boolean mActive = true;
        private final Map<Integer, Long> mEnabled = new HashMap<>();

        Connection(int id, int uid, int pid, String pkg) {
            mId = id;
            mUid = uid;
            mPid = pid;
            mPackage = pkg;
        }

        private synchronized boolean open() {
            if (mDestroyed) {
                return false;
            }
            if (!mOpened) {
                SensorWire.Response r = ask(mUid, mPackage, SensorWire.OP_OPEN,
                        SensorWire.open(mId));
                if (r.status != 0) {
                    return false;
                }
                mHandle = r.handle;
                mOpened = true;
            }
            return true;
        }

        private int status(byte[] request, int op) {
            SensorWire.Response r = ask(mUid, mPackage, op, request);
            if (r.status == SensorWire.ENODEV) {
                return NO_INIT;
            }
            return r.status == 0 ? NO_ERROR : BAD_VALUE;
        }

        int enable(int handle, long periodNs, long latencyNs) {
            SensorWire.Info s = sensor(handle);
            if (s == null || !canAccess(s, mUid)) {
                return BAD_VALUE;
            }
            if (!open()) {
                return NO_INIT;
            }
            long periodUs = Math.max(0, periodNs / 1000);
            if (inCappedSet(s.type) && periodUs < CAPPED_PERIOD_US && rateCapped(mUid)) {
                periodUs = CAPPED_PERIOD_US;
            }
            long latencyUs = s.fifoMax > 0 ? Math.max(0, latencyNs / 1000) : 0;
            int st = status(SensorWire.enable(mId, handle, Math.min(periodUs, 0xffffffffL),
                    Math.min(latencyUs, 0xffffffffL)), SensorWire.OP_ENABLE);
            if (st == NO_ERROR) {
                synchronized (this) {
                    mEnabled.put(handle, periodUs);
                }
                watch();
            }
            return st;
        }

        int disable(int handle) {
            synchronized (this) {
                if (!mOpened || mEnabled.remove(handle) == null) {
                    return BAD_VALUE;
                }
            }
            return status(SensorWire.disable(mId, handle), SensorWire.OP_DISABLE);
        }

        void updateActive() {
            boolean a = active(mPid);
            synchronized (this) {
                if (a == mActive || !mOpened || mDestroyed) {
                    return;
                }
                mActive = a;
            }
            Slog.i(TAG, mPackage + " sensors " + (a ? "resumed" : "paused (in the background)"));
            ask(mUid, mPackage, SensorWire.OP_ACTIVE, SensorWire.active(mId, a));
        }

        void destroy() {
            boolean opened;
            synchronized (this) {
                if (mDestroyed) {
                    return;
                }
                mDestroyed = true;
                opened = mOpened;
                mEnabled.clear();
            }
            synchronized (mConns) {
                mConns.remove(mId);
            }
            if (opened) {
                ask(mUid, mPackage, SensorWire.OP_CLOSE, SensorWire.close(mId));
            }
        }

        @Override
        protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) {
            if (code == DESTROY) {
                // BpSensorEventConnection::destroy writes no interface token.
                destroy();
                return true;
            }
            if (code < FIRST_CALL_TRANSACTION || code > CONFIGURE_CHANNEL) {
                return false;
            }
            data.enforceInterface(CONNECTION);
            switch (code) {
                case GET_SENSOR_CHANNEL: {
                    if (!open()) {
                        // BitTube(Parcel) reads no descriptor: the queue
                        // fails to initialize, as with no sensor service.
                        return true;
                    }
                    try {
                        FileDescriptor fd = Broker.openHandle(mHandle, O_PATH);
                        try {
                            reply.writeFileDescriptor(fd);
                        } finally {
                            android.system.Os.close(fd);
                        }
                    } catch (IOException | android.system.ErrnoException e) {
                        Slog.w(TAG, "no event channel: " + e.getMessage());
                    }
                    return true;
                }
                case ENABLE_DISABLE: {
                    int handle = data.readInt();
                    boolean enabled = data.readInt() != 0;
                    long periodNs = data.readLong();
                    long latencyNs = data.readLong();
                    data.readInt(); // reserved flags
                    reply.writeInt(enabled ? enable(handle, periodNs, latencyNs)
                            : disable(handle));
                    return true;
                }
                case SET_EVENT_RATE: {
                    int handle = data.readInt();
                    long periodNs = data.readLong();
                    boolean on;
                    synchronized (this) {
                        on = mEnabled.containsKey(handle);
                    }
                    reply.writeInt(on ? enable(handle, periodNs, 0) : BAD_VALUE);
                    return true;
                }
                case FLUSH_SENSOR: {
                    boolean any;
                    synchronized (this) {
                        any = !mEnabled.isEmpty();
                    }
                    reply.writeInt(any ? status(SensorWire.flush(mId), SensorWire.OP_FLUSH)
                            : BAD_VALUE);
                    return true;
                }
                case CONFIGURE_CHANNEL:
                    // Direct channels are not offered.
                    reply.writeInt(BAD_VALUE);
                    return true;
                default:
                    return false;
            }
        }
    }
}
