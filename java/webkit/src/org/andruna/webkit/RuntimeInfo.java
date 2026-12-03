/*
 * The installed WebView2 runtime, as the provider describes itself
 * (docs/decisions/0144).
 */
package org.andruna.webkit;

import org.json.JSONObject;

/**
 * The version of the WebView2 runtime the host finds (Evergreen), the one
 * source of the provider's version: the default user agent's
 * {@code Chrome/<version>} and the provider package's {@code versionName}
 * that the system server reports (it loads this class from
 * andruna-webkit.jar and calls {@link #version}).
 */
public final class RuntimeInfo {
    private RuntimeInfo() {}

    /**
     * The runtime's Chromium version ({@code 131.0.2903.112}), without the
     * channel a preview runtime adds ("canary"); null when no WebView2
     * runtime is installed or its version is not four numbers.
     */
    public static String version() {
        JSONObject r = HostBridge.query(HostBridge.op("version"));
        if (r.isNull("version")) return null;
        return numeric(r.optString("version", ""));
    }

    /** The leading {@code a.b.c.d} of {@code raw}, or null. */
    static String numeric(String raw) {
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
}
