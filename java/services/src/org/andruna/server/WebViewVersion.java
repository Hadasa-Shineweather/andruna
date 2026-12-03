package org.andruna.server;

/**
 * The WebView provider package's version from the installed WebView2
 * runtime's Chromium version (docs/decisions/0144). Plain Java, tested on
 * the host ({@code WebViewVersionTest}).
 *
 * <p>The version name is the Chromium version itself
 * ({@code 131.0.2903.112}), as Android's WebView packages name theirs, so
 * apps that read the major version from it get WebView2's. The version
 * code follows the scheme of Chromium's Android packages:
 * {@code BUILD * 100000 + PATCH * 100}, the last two digits (ABI and
 * variant there) zero.
 */
final class WebViewVersion {
    private WebViewVersion() {}

    /** The leading {@code a.b.c.d} of {@code raw} (a preview's channel dropped), or null. */
    static String numeric(String raw) {
        if (raw == null) return null;
        String v = raw.trim();
        int space = v.indexOf(' ');
        if (space >= 0) v = v.substring(0, space);
        String[] parts = v.split("\\.", -1);
        if (parts.length != 4) return null;
        for (String p : parts) {
            if (p.isEmpty() || p.length() > 9) return null;
            for (int i = 0; i < p.length(); i++) {
                if (p.charAt(i) < '0' || p.charAt(i) > '9') return null;
            }
        }
        return v;
    }

    /** The major version (131), or -1 when {@code version} is not a Chromium version. */
    static int major(String version) {
        String v = numeric(version);
        return v == null ? -1 : Integer.parseInt(v.substring(0, v.indexOf('.')));
    }

    /** The version code of {@code version}, or 0 when it is not a Chromium version. */
    static long versionCode(String version) {
        String v = numeric(version);
        if (v == null) return 0;
        String[] p = v.split("\\.");
        long build = Long.parseLong(p[2]);
        long patch = Math.min(Long.parseLong(p[3]), 999);
        return build * 100000 + patch * 100;
    }
}
