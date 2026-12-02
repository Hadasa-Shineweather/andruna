package org.andruna.server;

import org.andruna.server.gen.CompatTable;

import java.util.Arrays;

/**
 * The compatibility changes an app gets, as Android's PlatformCompat gives
 * them from the compat config: a change annotated {@code @EnabledAfter(N)}
 * is enabled when the app targets an SDK above N, {@code @EnabledSince(N)}
 * from N, {@code @Disabled} never, any other always. The table comes from
 * the framework's classes at build time ({@code java/services/tools/gen_compat.py}). The app
 * process enables every change not in the list bindApplication gives it
 * (AppCompatCallbacks), so without this list an app would get every
 * change of every later Android version (for example the edge-to-edge
 * enforcement of SDK 36, which ignores an app's opt-out).
 *
 * <p>Per-app overrides (the {@code platform_compat} service, adb) are not
 * supported.
 */
public final class Compat {
    private Compat() {}

    /** Whether change {@code i} of the table is enabled for {@code targetSdk}. */
    static boolean enabled(int kind, int sdk, int targetSdk) {
        switch (kind) {
            case CompatTable.NEVER:
                return false;
            case CompatTable.AFTER:
                return targetSdk > sdk;
            case CompatTable.SINCE:
                return targetSdk >= sdk;
            default:
                return true;
        }
    }

    /** The changes disabled for an app targeting {@code targetSdk}, sorted. */
    public static long[] disabledFor(int targetSdk) {
        long[] out = new long[CompatTable.IDS.length];
        int n = 0;
        for (int i = 0; i < CompatTable.IDS.length; i++) {
            if (!enabled(CompatTable.KIND[i], CompatTable.SDK[i], targetSdk)) {
                out[n++] = CompatTable.IDS[i];
            }
        }
        return Arrays.copyOf(out, n);
    }
}
