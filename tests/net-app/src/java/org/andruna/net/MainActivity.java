package org.andruna.net;

import android.app.Activity;
import android.net.ConnectivityManager;
import android.os.Bundle;
import android.util.Log;

import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.URL;

/**
 * The network test app (crates/andruna-sysd/tests/java_network.rs): what an
 * app's networking code does, on a background thread: the active network,
 * a name lookup, then an HTTPS request through the platform's
 * HttpURLConnection (okhttp on the boot class path, Conscrypt for TLS),
 * following redirects. Each step is reported at warning level as
 * "net: <step> <result>"; a failure reports the exception and its causes.
 * The host comes from the intent's "host" extra (default one.one.one.one).
 */
public class MainActivity extends Activity {
    private static final String TAG = "NetTest";

    private static void report(String s) {
        Log.w(TAG, "net: " + s);
    }

    private static String describe(Throwable e) {
        StringBuilder b = new StringBuilder();
        for (Throwable t = e; t != null; t = t.getCause()) {
            if (b.length() > 0) {
                b.append(" <- ");
            }
            b.append(t);
            StackTraceElement[] s = t.getStackTrace();
            if (s.length > 0) {
                b.append(" at ").append(s[0]);
            }
        }
        return b.toString();
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        String host = getIntent().getStringExtra("host");
        final String target = host != null ? host : "one.one.one.one";
        ConnectivityManager cm = getSystemService(ConnectivityManager.class);
        report("network " + (cm.getActiveNetwork() != null));
        new Thread(() -> {
            try {
                InetAddress[] a = InetAddress.getAllByName(target);
                report("lookup " + a.length);
            } catch (Throwable e) {
                report("lookup failed " + describe(e));
            }
            try {
                HttpURLConnection c =
                        (HttpURLConnection) new URL("https://" + target + "/").openConnection();
                c.setConnectTimeout(15000);
                c.setReadTimeout(15000);
                int code = c.getResponseCode();
                long n = 0;
                try (InputStream in = code < 400 ? c.getInputStream() : c.getErrorStream()) {
                    byte[] buf = new byte[8192];
                    for (int r; in != null && (r = in.read(buf)) > 0; ) {
                        n += r;
                    }
                }
                report("https " + code + " " + (n > 0 ? "body" : "empty"));
            } catch (Throwable e) {
                report("https failed " + describe(e));
            }
            report("done");
        }, "net-probe").start();
    }

    @Override
    protected void onResume() {
        super.onResume();
        finish();
    }
}
