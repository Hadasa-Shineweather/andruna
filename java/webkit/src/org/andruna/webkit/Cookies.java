/*
 * CookieManager on WebView2's cookie manager (ADR 0116).
 */
package org.andruna.webkit;

import android.webkit.CookieManager;
import android.webkit.ValueCallback;
import android.webkit.WebView;

import org.json.JSONException;
import org.json.JSONObject;

import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;

/**
 * The process's cookies are the WebView2 profile's (one per package). The
 * synchronous calls wait for the host's answer, which never waits for an
 * app thread, so they cannot deadlock with the main thread.
 */
final class Cookies extends CookieManager {
    private static final long WAIT_MS = 5000;

    private volatile boolean mAccept = true;
    private volatile boolean mFileScheme;

    private static JSONObject command(String op, String url, String value) {
        JSONObject c = HostBridge.op(op);
        try {
            if (url != null) c.put("url", url);
            if (value != null) c.put("value", value);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
        return c;
    }

    private static JSONObject await(JSONObject c) {
        CompletableFuture<JSONObject> f = new CompletableFuture<>();
        HostBridge.sendWithAnswer(c, f::complete);
        try {
            return f.get(WAIT_MS, TimeUnit.MILLISECONDS);
        } catch (Exception e) {
            return new JSONObject();
        }
    }

    private static void async(JSONObject c, ValueCallback<Boolean> callback) {
        HostBridge.sendWithAnswer(c, r -> {
            if (callback != null) {
                boolean ok = r.optBoolean("ok");
                HostBridge.main().post(() -> callback.onReceiveValue(ok));
            }
        });
    }

    @Override
    public void setAcceptCookie(boolean accept) {
        mAccept = accept;
    }

    @Override
    public boolean acceptCookie() {
        return mAccept;
    }

    @Override
    public void setAcceptThirdPartyCookies(WebView webview, boolean accept) {
        if (webview != null) webview.getSettings().setAcceptThirdPartyCookies(accept);
    }

    @Override
    public boolean acceptThirdPartyCookies(WebView webview) {
        return webview != null && webview.getSettings().getAcceptThirdPartyCookies();
    }

    @Override
    public void setCookie(String url, String value) {
        setCookie(url, value, null);
    }

    @Override
    public void setCookie(String url, String value, ValueCallback<Boolean> callback) {
        if (!mAccept || url == null || value == null) {
            if (callback != null) HostBridge.main().post(() -> callback.onReceiveValue(false));
            return;
        }
        async(command("cookieSet", url, value), callback);
    }

    @Override
    public String getCookie(String url) {
        if (url == null) return null;
        JSONObject r = await(command("cookieGet", url, null));
        return r.isNull("value") ? null : r.optString("value", null);
    }

    @Override
    public String getCookie(String url, boolean privateBrowsing) {
        return getCookie(url);
    }

    @Override
    public void removeSessionCookie() {
        removeSessionCookies(null);
    }

    @Override
    public void removeSessionCookies(ValueCallback<Boolean> callback) {
        JSONObject c = HostBridge.op("cookieRemove");
        try {
            c.put("sessionOnly", true);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
        async(c, callback);
    }

    @Override
    public void removeAllCookie() {
        removeAllCookies(null);
    }

    @Override
    public void removeAllCookies(ValueCallback<Boolean> callback) {
        JSONObject c = HostBridge.op("cookieRemove");
        try {
            c.put("sessionOnly", false);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
        async(c, callback);
    }

    @Override
    public boolean hasCookies() {
        // Only per URL in WebView2: unknown, reported as present so callers
        // still clear them.
        return true;
    }

    @Override
    public boolean hasCookies(boolean privateBrowsing) {
        return hasCookies();
    }

    @Override
    public void removeExpiredCookie() {
        // WebView2 drops expired cookies itself.
    }

    @Override
    public void flush() {
        // WebView2 writes its cookie store itself.
    }

    @Override
    protected boolean allowFileSchemeCookiesImpl() {
        return mFileScheme;
    }

    @Override
    protected void setAcceptFileSchemeCookiesImpl(boolean accept) {
        mFileScheme = accept;
    }
}
