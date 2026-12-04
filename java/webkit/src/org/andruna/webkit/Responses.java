/*
 * Answers to requests the host offered (ADR 0116): a response streamed to
 * WebView2, or the request left to it.
 */
package org.andruna.webkit;

import android.util.Log;
import android.webkit.WebResourceResponse;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.io.InputStream;
import java.util.Arrays;
import java.util.Map;

/**
 * The body travels in chunks: the answer carries the first one, the rest
 * follow as resourceData commands that the host puts straight into the
 * stream WebView2 reads. The host makes a chunk wait while its buffer is
 * full, so a large body is never held whole on either side; when WebView2
 * stops reading (the page went away), the host says so and the app's
 * stream is closed early.
 */
final class Responses {
    /** The size of one chunk. */
    static final int CHUNK = 128 * 1024;

    private Responses() {}

    private static void put(JSONObject o, String k, Object v) {
        try {
            o.put(k, v);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
    }

    /** Leaves the request to WebView2 (shouldInterceptRequest returned null). */
    static void pass(long token) {
        JSONObject c = HostBridge.op("resource");
        put(c, "token", token);
        put(c, "pass", true);
        HostBridge.send(c, null);
    }

    /** The app's response. A response without data is a 404, as Android's
     *  WebView answers it. */
    static void send(long token, WebResourceResponse r) {
        InputStream in;
        int status;
        String reason;
        Map<String, String> headers;
        String mime;
        String encoding;
        try {
            in = r.getData();
            status = r.getStatusCode();
            reason = r.getReasonPhrase();
            headers = r.getResponseHeaders();
            mime = r.getMimeType();
            encoding = r.getEncoding();
        } catch (RuntimeException x) {
            Log.w(HostBridge.TAG, "shouldInterceptRequest: unreadable response", x);
            send(token, 404, null, "text/plain", null, null, null, false);
            return;
        }
        if (in == null) {
            status = 404;
            reason = "Not Found";
        } else if (status == 0) {
            // The (mimeType, encoding, data) constructor sets no status:
            // Android's WebView answers 200 OK.
            status = 200;
            reason = null;
        }
        send(token, status, reason, mime, encoding, headers, in, false);
    }

    /** Reads up to {@code buf.length} bytes; fewer only at the stream's end. */
    private static int fill(InputStream in, byte[] buf) throws IOException {
        int n = 0;
        while (n < buf.length) {
            int k = in.read(buf, n, buf.length - n);
            if (k < 0) break;
            n += k;
        }
        return n;
    }

    /**
     * Sends a response; {@code in} (closed here) is its body, or null for
     * none. {@code cors}: the host's own file response, readable from any
     * origin.
     */
    static void send(long token, int status, String reason, String mime, String encoding,
            Map<String, String> headers, InputStream in, boolean cors) {
        JSONObject c = HostBridge.op("resource");
        put(c, "token", token);
        put(c, "status", status);
        put(c, "mime", mime == null ? "" : mime);
        if (reason != null) put(c, "reason", reason);
        if (encoding != null) put(c, "encoding", encoding);
        if (cors) put(c, "cors", true);
        if (headers != null && !headers.isEmpty()) {
            JSONArray h = new JSONArray();
            for (Map.Entry<String, String> e : headers.entrySet()) {
                if (e.getKey() == null || e.getValue() == null) continue;
                h.put(new JSONArray().put(e.getKey()).put(e.getValue()));
            }
            put(c, "headers", h);
        }
        if (in == null) {
            HostBridge.send(c, new byte[0]);
            return;
        }
        try (InputStream s = in) {
            byte[] buf = new byte[CHUNK];
            int n;
            try {
                n = fill(s, buf);
            } catch (IOException | RuntimeException x) {
                // Unreadable from the start: the request fails.
                put(c, "more", true);
                HostBridge.send(c, new byte[0]);
                more(token, new byte[0], true, true);
                return;
            }
            boolean end = n < CHUNK;
            put(c, "more", !end);
            HostBridge.send(c, Arrays.copyOf(buf, n));
            while (!end) {
                try {
                    n = fill(s, buf);
                } catch (IOException | RuntimeException x) {
                    Log.w(HostBridge.TAG, "response body: " + x);
                    more(token, new byte[0], true, true);
                    return;
                }
                end = n < CHUNK;
                if (!more(token, Arrays.copyOf(buf, n), end, false)) return;
            }
        } catch (IOException x) {
            // Closing the app's stream failed: the body is complete.
        }
    }

    /** A further chunk; false when WebView2 no longer reads the body. */
    private static boolean more(long token, byte[] chunk, boolean end, boolean failed) {
        JSONObject c = HostBridge.op("resourceData");
        put(c, "token", token);
        if (end) put(c, "end", true);
        if (failed) put(c, "failed", true);
        return HostBridge.call(c, chunk) == null;
    }
}
