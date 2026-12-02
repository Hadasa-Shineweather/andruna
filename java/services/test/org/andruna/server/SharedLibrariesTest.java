package org.andruna.server;

import java.util.Arrays;
import java.util.List;

/**
 * Host test of {@link SharedLibraries}: which apps get
 * org.apache.http.legacy on their class path. Run by
 * {@code python java/services/build.py --test}; exits 1 on a failure.
 */
public final class SharedLibrariesTest {
    private static int sFailures;

    private static void same(String[] got, String[] want, String what) {
        if (!Arrays.equals(got, want)) {
            sFailures++;
            System.out.println("FAIL " + what + ": " + Arrays.toString(got));
        }
    }

    public static void main(String[] args) {
        String[] apache = {"/system/framework/org.apache.http.legacy.jar"};
        List<String> asks = List.of("org.apache.http.legacy");
        List<String> other = List.of("androidx.window.extensions");
        same(SharedLibraries.files(null, null, 34), null, "current app without libraries");
        same(SharedLibraries.files(asks, null, 34), apache, "uses-library required");
        same(SharedLibraries.files(null, asks, 34), apache, "uses-library optional");
        same(SharedLibraries.files(other, other, 34), null, "other libraries only");
        same(SharedLibraries.files(null, null, 27), apache, "target below 28");
        same(SharedLibraries.files(null, null, 28), null, "target 28");
        if (sFailures > 0) {
            System.exit(1);
        }
        System.out.println("SharedLibrariesTest: ok");
    }
}
