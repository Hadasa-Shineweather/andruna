package org.andruna.server;

/**
 * Host test of {@link WebViewVersion}: the provider package's version
 * name and code from WebView2's version string. Run by
 * {@code python java/services/build.py --test}; exits 1 on a failure.
 */
public final class WebViewVersionTest {
    private static int sFailures;

    private static void same(Object got, Object want, String what) {
        if (got == null ? want != null : !got.equals(want)) {
            sFailures++;
            System.out.println("FAIL " + what + ": " + got + " (want " + want + ")");
        }
    }

    public static void main(String[] args) {
        same(WebViewVersion.numeric("131.0.2903.112"), "131.0.2903.112", "stable");
        same(WebViewVersion.numeric(" 120.0.2210.7 canary"), "120.0.2210.7", "preview channel");
        same(WebViewVersion.numeric("131.0.2903"), null, "three parts");
        same(WebViewVersion.numeric("131.0.x.1"), null, "not a number");
        same(WebViewVersion.numeric(""), null, "empty");
        same(WebViewVersion.numeric(null), null, "null");
        same(WebViewVersion.major("131.0.2903.112"), 131, "major");
        same(WebViewVersion.major("none"), -1, "major of nothing");
        // Chromium's own scheme: 120.0.6099.230 is 6099230xx.
        same(WebViewVersion.versionCode("120.0.6099.230"), 609923000L, "version code");
        same(WebViewVersion.versionCode("131.0.2903.112"), 290311200L, "version code 131");
        same(WebViewVersion.versionCode("bad"), 0L, "version code of nothing");
        if (sFailures > 0) {
            System.exit(1);
        }
        System.out.println("WebViewVersionTest: ok");
    }
}
