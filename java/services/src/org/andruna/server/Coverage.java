package org.andruna.server;

import android.os.Binder;
import android.os.IBinder;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/**
 * Which transactions of a service are implemented (ADR 0052).
 *
 * <p>A service extends the generated unsupported base of its interface and
 * overrides the methods it implements; those are the methods its class
 * declares. Every other call transaction is Android's unsupported path for
 * a method the service does not have: {@code onTransact} returns false, the
 * caller's Binder gets {@code UNKNOWN_TRANSACTION} and its proxy returns
 * the type's default (null, 0, false), exactly as when an app talks to a
 * service of an older release. The call is counted for the calling
 * package ({@link Missing}).
 */
public final class Coverage {
    private final String mService;
    private final Set<Integer> mImplemented = new HashSet<>();
    private final Map<Integer, String> mNames = new HashMap<>();

    /**
     * @param service the name in servicemanager (for the counters)
     * @param impl the service class
     * @param stub the interface's {@code Stub} class
     */
    public Coverage(String service, Class<?> impl, Class<?> stub) {
        mService = service;
        Map<String, Integer> codes = new HashMap<>();
        for (Field f : stub.getDeclaredFields()) {
            if (f.getName().startsWith("TRANSACTION_") && f.getType() == int.class
                    && Modifier.isStatic(f.getModifiers())) {
                try {
                    f.setAccessible(true);
                    int code = f.getInt(null);
                    String name = f.getName().substring("TRANSACTION_".length());
                    codes.put(name, code);
                    mNames.put(code, name);
                } catch (IllegalAccessException e) {
                    throw new IllegalStateException(e);
                }
            }
        }
        // The implemented methods: declared by the service class or a
        // superclass of Andruna's below the generated base.
        for (Class<?> c = impl; c != null && !c.getName().startsWith("org.andruna.server.gen.")
                && c.getName().startsWith("org.andruna."); c = c.getSuperclass()) {
            for (Method m : c.getDeclaredMethods()) {
                Integer code = codes.get(m.getName());
                if (code != null && Modifier.isPublic(m.getModifiers())) {
                    mImplemented.add(code);
                }
            }
        }
    }

    /** The implemented method names, for the documentation and tests. */
    public Set<String> implemented() {
        Set<String> out = new HashSet<>();
        for (int c : mImplemented) {
            out.add(mNames.get(c));
        }
        return out;
    }

    public int total() {
        return mNames.size();
    }

    /**
     * True when {@code code} is a call transaction the service does not
     * implement; it is counted then, and {@code onTransact} returns false.
     */
    public boolean unsupported(int code) {
        if (code < IBinder.FIRST_CALL_TRANSACTION || code > IBinder.LAST_CALL_TRANSACTION
                || mImplemented.contains(code)) {
            return false;
        }
        String name = mNames.get(code);
        Missing.count(Binder.getCallingUid(),
                mService + "." + (name != null ? name : "transaction" + code));
        return true;
    }
}
