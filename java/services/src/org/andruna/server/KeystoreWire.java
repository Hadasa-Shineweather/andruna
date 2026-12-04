package org.andruna.server;

import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * The keystore's messages inside the broker's keystore call (ADR 0091):
 * andruna-keystore's {@code wire::Request} and {@code wire::Response},
 * written and read as sysd does. Plain Java with no framework types, so the
 * host test checks it against crates/andruna-keystore/tests/golden/v1-wire.txt.
 *
 * <p>Little-endian; a {@code u8} kind, then the fields: strings and byte
 * strings a {@code u32} length and the bytes, options a {@code u8} flag and
 * the value, lists a {@code u32} count and the items. A key reference is
 * {@code u8} 0 and an alias or {@code u8} 1 and an id ({@code i64}). A key
 * parameter is its {@code i32} tag and a value whose form its tag type
 * gives: {@code i32} for ENUM, ENUM_REP, UINT, UINT_REP; {@code i64} for
 * ULONG, ULONG_REP, DATE; nothing for BOOL; a byte string for BYTES and
 * BIGNUM.
 */
public final class KeystoreWire {
    private KeystoreWire() {}

    // Request kinds.
    public static final int GET_KEY_ENTRY = 1;
    public static final int UPDATE_SUBCOMPONENT = 2;
    public static final int LIST = 3;
    public static final int COUNT = 4;
    public static final int DELETE = 5;
    public static final int GENERATE = 6;
    public static final int IMPORT = 7;
    public static final int BEGIN = 8;
    public static final int UPDATE_AAD = 9;
    public static final int UPDATE = 10;
    public static final int FINISH = 11;
    public static final int ABORT = 12;
    // Response kinds.
    public static final int DONE = 0x80;
    public static final int METADATA = 0x81;
    public static final int ALIASES = 0x82;
    public static final int COUNT_REPLY = 0x83;
    public static final int STARTED = 0x84;
    public static final int DATA = 0x85;
    public static final int ERROR = 0xFF;

    // Tag types (the top four bits of a tag).
    public static final int ENUM = 1 << 28;
    public static final int ENUM_REP = 2 << 28;
    public static final int UINT = 3 << 28;
    public static final int UINT_REP = 4 << 28;
    public static final int ULONG = 5 << 28;
    public static final int DATE = 6 << 28;
    public static final int BOOL = 7 << 28;
    public static final int BIGNUM = 8 << 28;
    public static final int BYTES = 9 << 28;
    public static final int ULONG_REP = 10 << 28;
    public static final int TYPE_MASK = 0xF << 28;

    /** A message that cannot be read. */
    public static final class DecodeException extends Exception {
        public DecodeException(String m) {
            super(m);
        }
    }

    /** What a tag's value is: 'i' (int), 'l' (long), 'b' (bool), 'y' (bytes). */
    public static char form(int tag) {
        switch (tag & TYPE_MASK) {
            case ENUM, ENUM_REP, UINT, UINT_REP:
                return 'i';
            case ULONG, ULONG_REP, DATE:
                return 'l';
            case BOOL:
                return 'b';
            case BIGNUM, BYTES:
                return 'y';
            default:
                return '?';
        }
    }

    /** A key parameter. */
    public static final class Param {
        public final int tag;
        public final int intValue;
        public final long longValue;
        public final byte[] bytes;

        private Param(int tag, int i, long l, byte[] b) {
            this.tag = tag;
            this.intValue = i;
            this.longValue = l;
            this.bytes = b;
        }

        public static Param ofInt(int tag, int v) {
            return new Param(tag, v, 0, null);
        }

        public static Param ofLong(int tag, long v) {
            return new Param(tag, 0, v, null);
        }

        public static Param ofBool(int tag) {
            return new Param(tag, 0, 0, null);
        }

        public static Param ofBytes(int tag, byte[] b) {
            return new Param(tag, 0, 0, b);
        }
    }

    /** A key: an alias in the caller's namespace, or a key id. */
    public static final class KeyRef {
        public final String alias;
        public final long id;

        private KeyRef(String alias, long id) {
            this.alias = alias;
            this.id = id;
        }

        public static KeyRef alias(String a) {
            return new KeyRef(a, 0);
        }

        public static KeyRef id(long id) {
            return new KeyRef(null, id);
        }
    }

    /** A request; the fields its kind uses are set. */
    public static final class Request {
        public int kind;
        public KeyRef key;
        public String alias;
        public boolean attestationKey;
        public List<Param> params = new ArrayList<>();
        public byte[] data;
        public byte[] cert;
        public byte[] chain;
        public String startPast;
        public long op;
        public byte[] input;
        public byte[] signature;

        public Request(int kind) {
            this.kind = kind;
        }
    }

    /** One authorization of a key: the security level enforcing it. */
    public static final class Auth {
        public final int level;
        public final Param param;

        public Auth(int level, Param param) {
            this.level = level;
            this.param = param;
        }
    }

    /** A response; the fields its kind uses are set. */
    public static final class Response {
        public int kind;
        // METADATA
        public long id;
        public String alias;
        public int level;
        public List<Auth> authorizations = new ArrayList<>();
        public byte[] cert;
        public byte[] chain;
        public long modifiedMs;
        // ALIASES
        public List<String> aliases = new ArrayList<>();
        // COUNT_REPLY
        public long count;
        // STARTED
        public long op;
        public List<Param> params = new ArrayList<>();
        /** The operation's challenge, for a key needing the user's authentication for each use. */
        public Long challenge;
        // DATA
        public byte[] data;
        // ERROR
        public int code;
        public String message;

        public Response(int kind) {
            this.kind = kind;
        }
    }

    // --- writing --------------------------------------------------------------

    private static final class W {
        final ByteArrayOutputStream out = new ByteArrayOutputStream();

        W u8(int v) {
            out.write(v & 0xFF);
            return this;
        }

        W u32(long v) {
            for (int i = 0; i < 4; i++) {
                out.write((int) (v >>> (8 * i)) & 0xFF);
            }
            return this;
        }

        W u64(long v) {
            for (int i = 0; i < 8; i++) {
                out.write((int) (v >>> (8 * i)) & 0xFF);
            }
            return this;
        }

        W bool(boolean b) {
            return u8(b ? 1 : 0);
        }

        W bytes(byte[] b) {
            u32(b.length);
            out.write(b, 0, b.length);
            return this;
        }

        W str(String s) {
            return bytes(s.getBytes(StandardCharsets.UTF_8));
        }

        W optBytes(byte[] b) {
            return b == null ? u8(0) : u8(1).bytes(b);
        }

        W optStr(String s) {
            return s == null ? u8(0) : u8(1).str(s);
        }

        W key(KeyRef k) {
            return k.alias != null ? u8(0).str(k.alias) : u8(1).u64(k.id);
        }

        W param(Param p) {
            u32(p.tag);
            switch (form(p.tag)) {
                case 'i' -> u32(p.intValue);
                case 'l' -> u64(p.longValue);
                case 'b' -> { }
                case 'y' -> bytes(p.bytes != null ? p.bytes : new byte[0]);
                default -> throw new IllegalArgumentException("tag " + p.tag + " has no type");
            }
            return this;
        }

        W params(List<Param> ps) {
            u32(ps.size());
            for (Param p : ps) {
                param(p);
            }
            return this;
        }
    }

    public static byte[] encode(Request r) {
        W w = new W().u8(r.kind);
        switch (r.kind) {
            case GET_KEY_ENTRY, DELETE -> w.key(r.key);
            case UPDATE_SUBCOMPONENT -> w.key(r.key).optBytes(r.cert).optBytes(r.chain);
            case LIST -> w.optStr(r.startPast);
            case COUNT -> { }
            case GENERATE -> w.str(r.alias).bool(r.attestationKey).params(r.params);
            case IMPORT -> w.str(r.alias).bool(r.attestationKey).params(r.params).bytes(r.data);
            case BEGIN -> w.key(r.key).params(r.params);
            case UPDATE_AAD, UPDATE -> w.u64(r.op).bytes(r.data);
            case FINISH -> w.u64(r.op).optBytes(r.input).optBytes(r.signature);
            case ABORT -> w.u64(r.op);
            default -> throw new IllegalArgumentException("request kind " + r.kind);
        }
        return w.out.toByteArray();
    }

    public static byte[] encode(Response r) {
        W w = new W().u8(r.kind);
        switch (r.kind) {
            case DONE -> { }
            case METADATA -> {
                w.u64(r.id).str(r.alias).u32(r.level).u32(r.authorizations.size());
                for (Auth a : r.authorizations) {
                    w.u32(a.level).param(a.param);
                }
                w.optBytes(r.cert).optBytes(r.chain).u64(r.modifiedMs);
            }
            case ALIASES -> {
                w.u32(r.aliases.size());
                for (String s : r.aliases) {
                    w.str(s);
                }
            }
            case COUNT_REPLY -> w.u32(r.count);
            case STARTED -> {
                w.u64(r.op).params(r.params);
                if (r.challenge == null) {
                    w.u8(0);
                } else {
                    w.u8(1).u64(r.challenge);
                }
            }
            case DATA -> w.optBytes(r.data);
            case ERROR -> w.u32(r.code).str(r.message);
            default -> throw new IllegalArgumentException("response kind " + r.kind);
        }
        return w.out.toByteArray();
    }

    // --- reading --------------------------------------------------------------

    private static final class R {
        final byte[] b;
        int pos;

        R(byte[] b) {
            this.b = b;
        }

        byte[] take(int n) throws DecodeException {
            if (n < 0 || b.length - pos < n) {
                throw new DecodeException("truncated");
            }
            byte[] out = Arrays.copyOfRange(b, pos, pos + n);
            pos += n;
            return out;
        }

        int u8() throws DecodeException {
            return take(1)[0] & 0xFF;
        }

        long u32() throws DecodeException {
            byte[] x = take(4);
            long v = 0;
            for (int i = 3; i >= 0; i--) {
                v = (v << 8) | (x[i] & 0xFF);
            }
            return v;
        }

        int i32() throws DecodeException {
            return (int) u32();
        }

        long u64() throws DecodeException {
            byte[] x = take(8);
            long v = 0;
            for (int i = 7; i >= 0; i--) {
                v = (v << 8) | (x[i] & 0xFF);
            }
            return v;
        }

        boolean bool() throws DecodeException {
            return u8() != 0;
        }

        byte[] bytes() throws DecodeException {
            long n = u32();
            if (n > b.length - pos) {
                throw new DecodeException("truncated");
            }
            return take((int) n);
        }

        String str() throws DecodeException {
            return new String(bytes(), StandardCharsets.UTF_8);
        }

        byte[] optBytes() throws DecodeException {
            return bool() ? bytes() : null;
        }

        String optStr() throws DecodeException {
            return bool() ? str() : null;
        }

        int count(int min) throws DecodeException {
            long n = u32();
            if (n > (b.length - pos) / Math.max(1, min)) {
                throw new DecodeException("truncated");
            }
            return (int) n;
        }

        KeyRef key() throws DecodeException {
            return switch (u8()) {
                case 0 -> KeyRef.alias(str());
                case 1 -> KeyRef.id(u64());
                default -> throw new DecodeException("key reference");
            };
        }

        Param param() throws DecodeException {
            int tag = i32();
            return switch (form(tag)) {
                case 'i' -> Param.ofInt(tag, i32());
                case 'l' -> Param.ofLong(tag, u64());
                case 'b' -> Param.ofBool(tag);
                case 'y' -> Param.ofBytes(tag, bytes());
                default -> throw new DecodeException("tag " + tag + " has no type");
            };
        }

        List<Param> params() throws DecodeException {
            int n = count(4);
            List<Param> out = new ArrayList<>(n);
            for (int i = 0; i < n; i++) {
                out.add(param());
            }
            return out;
        }

        void end() throws DecodeException {
            if (pos != b.length) {
                throw new DecodeException("trailing bytes");
            }
        }
    }

    public static Request decodeRequest(byte[] b) throws DecodeException {
        R r = new R(b);
        Request q = new Request(r.u8());
        switch (q.kind) {
            case GET_KEY_ENTRY, DELETE -> q.key = r.key();
            case UPDATE_SUBCOMPONENT -> {
                q.key = r.key();
                q.cert = r.optBytes();
                q.chain = r.optBytes();
            }
            case LIST -> q.startPast = r.optStr();
            case COUNT -> { }
            case GENERATE -> {
                q.alias = r.str();
                q.attestationKey = r.bool();
                q.params = r.params();
            }
            case IMPORT -> {
                q.alias = r.str();
                q.attestationKey = r.bool();
                q.params = r.params();
                q.data = r.bytes();
            }
            case BEGIN -> {
                q.key = r.key();
                q.params = r.params();
            }
            case UPDATE_AAD, UPDATE -> {
                q.op = r.u64();
                q.data = r.bytes();
            }
            case FINISH -> {
                q.op = r.u64();
                q.input = r.optBytes();
                q.signature = r.optBytes();
            }
            case ABORT -> q.op = r.u64();
            default -> throw new DecodeException("request kind " + q.kind);
        }
        r.end();
        return q;
    }

    public static Response decodeResponse(byte[] b) throws DecodeException {
        R r = new R(b);
        Response s = new Response(r.u8());
        switch (s.kind) {
            case DONE -> { }
            case METADATA -> {
                s.id = r.u64();
                s.alias = r.str();
                s.level = r.i32();
                int n = r.count(8);
                for (int i = 0; i < n; i++) {
                    int level = r.i32();
                    s.authorizations.add(new Auth(level, r.param()));
                }
                s.cert = r.optBytes();
                s.chain = r.optBytes();
                s.modifiedMs = r.u64();
            }
            case ALIASES -> {
                int n = r.count(4);
                for (int i = 0; i < n; i++) {
                    s.aliases.add(r.str());
                }
            }
            case COUNT_REPLY -> s.count = r.u32();
            case STARTED -> {
                s.op = r.u64();
                s.params = r.params();
                int has = r.u8();
                if (has > 1) {
                    throw new DecodeException("bad challenge flag " + has);
                }
                s.challenge = has == 1 ? r.u64() : null;
            }
            case DATA -> s.data = r.optBytes();
            case ERROR -> {
                s.code = r.i32();
                s.message = r.str();
            }
            default -> throw new DecodeException("response kind " + s.kind);
        }
        r.end();
        return s;
    }
}
