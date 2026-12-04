package org.andruna.webview;

import android.content.Context;
import android.net.Uri;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.Map;

/**
 * The app's local server, as hybrid app frameworks build it on
 * shouldInterceptRequest: https://localhost/ serves the APK's assets under
 * web/ and a few generated responses; https://appassets.androidplatform.net
 * /assets/ serves the assets (as androidx's asset loader does).
 */
final class LocalServer {
    private LocalServer() {}

    static boolean handles(Uri u) {
        return "https".equals(u.getScheme())
                && ("localhost".equals(u.getHost())
                        || "appassets.androidplatform.net".equals(u.getHost()));
    }

    private static WebResourceResponse text(int status, String reason, String mime,
            Map<String, String> headers, String body) {
        return new WebResourceResponse(mime, "utf-8", status, reason, headers,
                new ByteArrayInputStream(body.getBytes(StandardCharsets.UTF_8)));
    }

    private static String mime(String name) {
        if (name.endsWith(".html")) return "text/html";
        if (name.endsWith(".js")) return "text/javascript";
        if (name.endsWith(".css")) return "text/css";
        return "text/plain";
    }

    private static WebResourceResponse asset(Context c, String name) {
        try {
            InputStream in = c.getAssets().open(name);
            return new WebResourceResponse(mime(name), "utf-8", in);
        } catch (IOException e) {
            return text(404, "Not Found", "text/plain", Collections.emptyMap(), "");
        }
    }

    static WebResourceResponse serve(Context c, WebResourceRequest req) {
        Uri u = req.getUrl();
        String path = u.getPath() == null ? "/" : u.getPath();
        if (!handles(u)) return null;
        if ("appassets.androidplatform.net".equals(u.getHost())) {
            return path.startsWith("/assets/") ? asset(c, path.substring("/assets/".length()))
                    : text(404, "Not Found", "text/plain", Collections.emptyMap(), "");
        }
        switch (path) {
            case "/":
                return asset(c, "web/index.html");
            case "/api/data": {
                Map<String, String> h = new HashMap<>();
                h.put("X-Andruna", "generated");
                h.put("Cache-Control", "no-store");
                return text(200, "Fine", "application/json", h, "{\"n\":42}");
            }
            case "/api/echo":
                MainActivity.report("echo " + req.getMethod() + " x-req="
                        + req.getRequestHeaders().get("X-Req"));
                return text(201, "Created", "text/plain", Collections.emptyMap(), "created");
            case "/missing":
                return text(404, "Not Found", "text/plain", Collections.emptyMap(),
                        "nothing here");
            case "/big.bin": {
                // 3 MB: more than one chunk and more than the host buffers.
                byte[] b = new byte[3 << 20];
                Arrays.fill(b, (byte) 7);
                b[0] = 1;
                b[b.length - 1] = 9;
                return new WebResourceResponse("application/octet-stream", null,
                        new ByteArrayInputStream(b));
            }
            case "/sw-probe":
                return text(200, "OK", "text/plain", Collections.emptyMap(), "probe");
            default:
                return asset(c, "web" + path);
        }
    }
}
