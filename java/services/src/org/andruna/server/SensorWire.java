package org.andruna.server;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * The sensor messages between the system server and sysd (ADR 0167),
 * carried as bytes by the broker channel ({@code SENSOR},
 * {@code SENSOR_REPLY}). The same format as andruna-sensors' {@code wire}
 * module; both are tested against
 * crates/andruna-sensors/tests/golden/v1-sensors.txt.
 */
public final class SensorWire {
    private SensorWire() {}

    public static final int OP_LIST = 1;
    public static final int OP_OPEN = 2;
    public static final int OP_ENABLE = 3;
    public static final int OP_DISABLE = 4;
    public static final int OP_FLUSH = 5;
    public static final int OP_CLOSE = 6;
    public static final int OP_ACTIVE = 7;

    public static final int ENODEV = -19;
    public static final int EINVAL = -22;
    public static final int EIO = -5;

    /** A sensor of the PC, as sysd describes it. */
    public static final class Info {
        public int handle;
        public int type;
        public String name = "";
        public String vendor = "";
        public int version;
        public float maxRange;
        public float resolution;
        public float powerMa;
        public int minDelayUs;
        public int maxDelayUs;
        public int fifoMax;
        public int flags;
        /** The permission an app needs, or "". */
        public String permission = "";
    }

    /** A response: its status, and the op's fields when it is 0. */
    public static final class Response {
        public int status;
        public List<Info> sensors = new ArrayList<>();
        public long handle;
    }

    /** A malformed message. */
    public static final class MalformedException extends Exception {
        public MalformedException() {
            super("malformed sensor message");
        }
    }

    private static final class Writer {
        private final ByteArrayOutputStream mOut = new ByteArrayOutputStream();

        Writer u8(int v) {
            mOut.write(v & 0xff);
            return this;
        }

        Writer u32(long v) {
            for (int i = 0; i < 4; i++) {
                u8((int) (v >> (8 * i)));
            }
            return this;
        }

        byte[] bytes() {
            return mOut.toByteArray();
        }
    }

    private static final class Reader {
        private final byte[] mB;
        private int mAt;

        Reader(byte[] b) {
            mB = b;
        }

        private void need(int n) throws MalformedException {
            if (mB.length - mAt < n) {
                throw new MalformedException();
            }
        }

        int u8() throws MalformedException {
            need(1);
            return mB[mAt++] & 0xff;
        }

        int u16() throws MalformedException {
            return u8() | u8() << 8;
        }

        int i32() throws MalformedException {
            return u16() | u16() << 16;
        }

        long u64() throws MalformedException {
            return (i32() & 0xffffffffL) | ((long) i32()) << 32;
        }

        float f32() throws MalformedException {
            return Float.intBitsToFloat(i32());
        }

        String str() throws MalformedException {
            int n = u16();
            need(n);
            String s = new String(mB, mAt, n, StandardCharsets.UTF_8);
            mAt += n;
            return s;
        }

        void end() throws MalformedException {
            if (mAt != mB.length) {
                throw new MalformedException();
            }
        }
    }

    public static byte[] list() {
        return new Writer().u8(OP_LIST).bytes();
    }

    public static byte[] open(int conn) {
        return new Writer().u8(OP_OPEN).u32(conn).bytes();
    }

    public static byte[] enable(int conn, int sensor, long periodUs, long latencyUs) {
        return new Writer().u8(OP_ENABLE).u32(conn).u32(sensor).u32(periodUs).u32(latencyUs)
                .bytes();
    }

    public static byte[] disable(int conn, int sensor) {
        return new Writer().u8(OP_DISABLE).u32(conn).u32(sensor).bytes();
    }

    public static byte[] flush(int conn) {
        return new Writer().u8(OP_FLUSH).u32(conn).bytes();
    }

    public static byte[] close(int conn) {
        return new Writer().u8(OP_CLOSE).u32(conn).bytes();
    }

    public static byte[] active(int conn, boolean active) {
        return new Writer().u8(OP_ACTIVE).u32(conn).u8(active ? 1 : 0).bytes();
    }

    /** The response to a request of {@code op}. */
    public static Response decode(int op, byte[] b) throws MalformedException {
        Reader r = new Reader(b);
        Response resp = new Response();
        resp.status = r.i32();
        if (resp.status != 0) {
            r.end();
            return resp;
        }
        if (op == OP_LIST) {
            long n = r.i32() & 0xffffffffL;
            if (n > b.length) {
                throw new MalformedException();
            }
            for (long i = 0; i < n; i++) {
                Info s = new Info();
                s.handle = r.i32();
                s.type = r.i32();
                s.name = r.str();
                s.vendor = r.str();
                s.version = r.i32();
                s.maxRange = r.f32();
                s.resolution = r.f32();
                s.powerMa = r.f32();
                s.minDelayUs = r.i32();
                s.maxDelayUs = r.i32();
                s.fifoMax = r.i32();
                s.flags = r.i32();
                s.permission = r.str();
                resp.sensors.add(s);
            }
        } else if (op == OP_OPEN) {
            resp.handle = r.u64();
        }
        r.end();
        return resp;
    }
}
