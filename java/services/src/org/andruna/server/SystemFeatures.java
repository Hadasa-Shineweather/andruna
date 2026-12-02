package org.andruna.server;

import android.content.pm.FeatureInfo;
import android.content.pm.PackageManager;
import android.util.ArrayMap;

/**
 * The features the system declares: only those Andruna backs
 * (docs/spec/06-compatibility-policy.md, rule 3). The same list fills the
 * system features cache apps map ({@link ActivityManagerService}) and
 * answers {@link PackageManagerService#hasSystemFeature}.
 *
 * <ul>
 *   <li>{@code android.software.webview}: WebView on WebView2
 *       (docs/decisions/0116).
 * </ul>
 */
final class SystemFeatures {
    private SystemFeatures() {}

    private static final String[] DECLARED = {PackageManager.FEATURE_WEBVIEW};

    static ArrayMap<String, FeatureInfo> declared() {
        ArrayMap<String, FeatureInfo> m = new ArrayMap<>();
        for (String name : DECLARED) {
            FeatureInfo f = new FeatureInfo();
            f.name = name;
            f.version = 0;
            m.put(name, f);
        }
        return m;
    }

    static boolean has(String name, int version) {
        for (String d : DECLARED) {
            if (d.equals(name)) return version <= 0;
        }
        return false;
    }
}
