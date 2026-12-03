package org.andruna.ca;

import android.app.Activity;
import android.os.Bundle;
import android.util.Base64;
import android.util.Log;

import java.io.ByteArrayInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.InetAddress;
import java.net.URL;
import java.security.KeyFactory;
import java.security.KeyStore;
import java.security.PrivateKey;
import java.security.cert.Certificate;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import java.security.spec.PKCS8EncodedKeySpec;
import java.util.Collections;

import javax.net.ssl.HttpsURLConnection;
import javax.net.ssl.KeyManagerFactory;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLServerSocket;
import javax.net.ssl.SSLSocket;

/**
 * The CA store and proxy test app (crates/andruna-sysd/tests/ca_store_app.rs,
 * ADR 0148), on a background thread:
 *
 * <ol>
 *   <li>the proxy the platform set ("proxy host:port|none");
 *   <li>a cleartext request to http://andruna.test/ through it ("http
 *       code body");
 *   <li>an HTTPS request to its own TLS server on localhost, whose
 *       certificate a test root signed ("https code" or "https failed
 *       ..."), with the platform's default trust;
 *   <li>whether AndroidCAStore lists the test root as a system and as a
 *       user certificate ("system-root yes|no", "user-root yes|no").
 * </ol>
 *
 * Each step is reported at warning level as "ca: ...", then "ca: done".
 */
public class MainActivity extends Activity {
    private static final String TAG = "CaTest";

    private static void report(String s) {
        Log.w(TAG, "ca: " + s);
    }

    private static String describe(Throwable e) {
        StringBuilder b = new StringBuilder();
        for (Throwable t = e; t != null; t = t.getCause()) {
            if (b.length() > 0) {
                b.append(" <- ");
            }
            b.append(t);
        }
        return b.toString().replace('\n', ' ');
    }

    private static String fetch(String url) throws Exception {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(15000);
        c.setReadTimeout(15000);
        int code = c.getResponseCode();
        StringBuilder body = new StringBuilder();
        try (InputStream in = code < 400 ? c.getInputStream() : c.getErrorStream()) {
            byte[] buf = new byte[256];
            for (int r; in != null && (r = in.read(buf)) > 0; ) {
                body.append(new String(buf, 0, r, "UTF-8"));
            }
        }
        return code + " " + body.toString().trim();
    }

    /** A TLS server on localhost answering one request per connection. */
    private static int startServer() throws Exception {
        CertificateFactory cf = CertificateFactory.getInstance("X.509");
        Certificate cert = cf.generateCertificate(
                new ByteArrayInputStream(Base64.decode(Keys.SERVER_CERT, Base64.DEFAULT)));
        PrivateKey key = KeyFactory.getInstance("EC").generatePrivate(
                new PKCS8EncodedKeySpec(Base64.decode(Keys.SERVER_KEY, Base64.DEFAULT)));
        KeyStore ks = KeyStore.getInstance(KeyStore.getDefaultType());
        ks.load(null, null);
        ks.setKeyEntry("server", key, new char[0], new Certificate[] {cert});
        KeyManagerFactory kmf =
                KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm());
        kmf.init(ks, new char[0]);
        SSLContext ctx = SSLContext.getInstance("TLS");
        ctx.init(kmf.getKeyManagers(), null, null);
        SSLServerSocket server = (SSLServerSocket) ctx.getServerSocketFactory()
                .createServerSocket(0, 8, InetAddress.getByName("127.0.0.1"));
        Thread t = new Thread(() -> {
            while (true) {
                try (SSLSocket s = (SSLSocket) server.accept()) {
                    InputStream in = s.getInputStream();
                    // The request's head.
                    int state = 0;
                    for (int b; state < 4 && (b = in.read()) >= 0; ) {
                        state = (b == '\r' || b == '\n') ? state + 1 : 0;
                    }
                    OutputStream out = s.getOutputStream();
                    out.write("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                            .getBytes("UTF-8"));
                    out.flush();
                } catch (Exception e) {
                    // A refused handshake ends that connection only.
                }
            }
        }, "ca-tls-server");
        t.setDaemon(true);
        t.start();
        return server.getLocalPort();
    }

    private static boolean listed(KeyStore ks, String prefix) throws Exception {
        for (String alias : Collections.list(ks.aliases())) {
            if (!alias.startsWith(prefix)) {
                continue;
            }
            Certificate c = ks.getCertificate(alias);
            if (c instanceof X509Certificate && ((X509Certificate) c)
                    .getSubjectX500Principal().getName().contains("CN=Andruna Test Root CA")) {
                return true;
            }
        }
        return false;
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        new Thread(() -> {
            String host = System.getProperty("https.proxyHost");
            report("proxy " + (host == null ? "none"
                    : host + ":" + System.getProperty("https.proxyPort")));
            try {
                report("http " + fetch("http://andruna.test/"));
            } catch (Throwable e) {
                report("http failed " + describe(e));
            }
            try {
                int port = startServer();
                HttpsURLConnection.setFollowRedirects(false);
                report("https " + fetch("https://localhost:" + port + "/"));
            } catch (Throwable e) {
                report("https failed " + describe(e));
            }
            try {
                KeyStore ks = KeyStore.getInstance("AndroidCAStore");
                ks.load(null, null);
                report("system-root " + (listed(ks, "system:") ? "yes" : "no"));
                report("user-root " + (listed(ks, "user:") ? "yes" : "no"));
            } catch (Throwable e) {
                report("store failed " + describe(e));
            }
            report("done");
        }, "ca-probe").start();
    }

    @Override
    protected void onResume() {
        super.onResume();
        finish();
    }
}
