package org.andruna.server;

import java.util.List;

/**
 * The shared library jars the package manager puts on an app's class path
 * (ApplicationInfo.sharedLibraryFiles), as Android's package manager links
 * them. The only one Andruna ships is org.apache.http.legacy, which Android
 * keeps out of the boot class path: an app gets it when it asks for it
 * ({@code uses-library}, required or optional) or targets an API level
 * below 28 (Android adds it to those apps' libraries).
 */
final class SharedLibraries {
    static final String APACHE_HTTP = "org.apache.http.legacy";
    static final String APACHE_HTTP_JAR = "/system/framework/org.apache.http.legacy.jar";
    /** Build.VERSION_CODES.P. */
    static final int P = 28;

    private SharedLibraries() {}

    /** The jars for the manifest's library lists; null without any, as Android leaves it. */
    static String[] files(List<String> uses, List<String> optional, int targetSdk) {
        boolean apache = targetSdk < P
                || (uses != null && uses.contains(APACHE_HTTP))
                || (optional != null && optional.contains(APACHE_HTTP));
        return apache ? new String[] {APACHE_HTTP_JAR} : null;
    }
}
