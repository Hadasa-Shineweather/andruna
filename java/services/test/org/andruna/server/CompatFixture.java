package org.andruna.server;

import android.compat.annotation.ChangeId;
import android.compat.annotation.Disabled;
import android.compat.annotation.EnabledAfter;
import android.compat.annotation.EnabledSince;

/**
 * Compatibility changes declared as the framework declares them, for
 * {@link CompatTest}: the host test reads this class file with
 * tools/gen_compat.py, as the build reads the framework's.
 */
final class CompatFixture {
    private CompatFixture() {}

    /** As ENFORCE_EDGE_TO_EDGE (Android 15). */
    @ChangeId
    @EnabledSince(targetSdkVersion = 35)
    static final long SINCE_35 = 309578419L;

    /** As DISABLE_OPT_OUT_EDGE_TO_EDGE (Android 16). */
    @ChangeId
    @EnabledSince(targetSdkVersion = 36)
    static final long SINCE_36 = 377864165L;

    @ChangeId
    @EnabledAfter(targetSdkVersion = 29)
    static final long AFTER_29 = 200L;

    @ChangeId
    @Disabled
    static final long NEVER = 300L;

    @ChangeId
    static final long ALWAYS = 400L;

    /** Not a change: no @ChangeId. */
    static final long NOT_A_CHANGE = 500L;
}
