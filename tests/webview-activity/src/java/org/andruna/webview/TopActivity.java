package org.andruna.webview;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.util.Log;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.WebView;
import android.webkit.WebViewClient;

/**
 * A WebView that fills the activity's window from its very top, in a
 * full-screen theme, edge to edge, with the system bars hidden (immersive),
 * as many hybrid apps start. The page is one solid color. The WebView test
 * (crates/andruna-sysd/tests/webview_activity.rs) checks that the task
 * window's title bar stays above it: the WebView's window must not cover the
 * caption, its buttons or its drag area.
 */
public class TopActivity extends Activity {
    /** The page's background, also the status bar color the app reports. */
    static final int PAGE = 0xFF0A0B10;

    static void report(String s) {
        Log.w("WebViewTest", "webview: " + s);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().setStatusBarColor(PAGE);
        getWindow().setDecorFitsSystemWindows(false);
        WebView web = new WebView(this);
        web.setBackgroundColor(PAGE);
        web.setWebViewClient(new WebViewClient() {
            @Override
            public void onPageFinished(WebView view, String url) {
                report("top-finished " + url);
            }
        });
        setContentView(web);
        WindowInsetsController c = getWindow().getInsetsController();
        if (c != null) {
            c.hide(WindowInsets.Type.systemBars());
            c.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        }
        web.loadData("<html><body style='margin:0;background:#0A0B10;height:100vh'>"
                + "</body></html>", "text/html", "utf-8");
        report("top-created");
    }
}
