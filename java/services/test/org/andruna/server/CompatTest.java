package org.andruna.server;

import java.util.Arrays;

/**
 * Host test of {@link Compat} with the table tools/gen_compat.py generated
 * from {@link CompatFixture}'s class file: the changes an app gets for its
 * target SDK. Run by {@code python java/services/build.py --test}; exits 1
 * on a failure.
 */
public final class CompatTest {
    private static int sFailures;

    private static void check(long[] got, long[] want, String what) {
        if (!Arrays.equals(got, want)) {
            sFailures++;
            System.out.println("FAIL " + what + ": " + Arrays.toString(got)
                    + ", want " + Arrays.toString(want));
        }
    }

    public static void main(String[] args) {
        // Sorted ids; NOT_A_CHANGE is not in the table, ALWAYS never disabled.
        check(Compat.disabledFor(28), new long[] {200L, 300L, 309578419L, 377864165L},
                "an app targeting 28");
        check(Compat.disabledFor(30), new long[] {300L, 309578419L, 377864165L},
                "an app targeting 30 (after 29)");
        // An app targeting 35 is edge to edge, and its opt-out still counts
        // (DISABLE_OPT_OUT_EDGE_TO_EDGE is disabled for it).
        check(Compat.disabledFor(35), new long[] {300L, 377864165L}, "an app targeting 35");
        check(Compat.disabledFor(36), new long[] {300L}, "an app targeting 36");
        System.out.println("compat: " + sFailures + " failures");
        if (sFailures != 0) {
            System.exit(1);
        }
    }
}
