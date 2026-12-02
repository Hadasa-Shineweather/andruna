package org.andruna.webview;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.util.Log;
import android.view.Gravity;
import android.webkit.ConsoleMessage;
import android.webkit.CookieManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * A header and a WebView below it. The WebView loads a page from the
 * APK's assets that calls a JavaScript interface, logs to the console and
 * styles itself from an asset; then the activity walks through
 * evaluateJavascript, a link the page follows (shouldOverrideUrlLoading),
 * back, loadDataWithBaseURL and cookies. Every callback is reported at
 * warning level ("webview: ..."), which sysd logs; the WebView test
 * (crates/andruna-sysd/tests/webview_activity.rs) reads the reports.
 */
public class MainActivity extends Activity {
    /** The header's color; the page's background is in style.css. */
    static final int HEADER = 0xFF00897B;

    private WebView mWeb;
    private int mFinished;

    static void report(String s) {
        Log.w("WebViewTest", "webview: " + s);
    }

    /** The page's interface object ("Android"). */
    public static final class Bridge {
        @JavascriptInterface
        public String greet(String who, int times) {
            report("js-call greet " + who + " " + times + " on " + Thread.currentThread().getName());
            return "Hello " + who + " x" + times;
        }

        @JavascriptInterface
        public void done(String what) {
            report("js-done " + what);
        }

        /** Not annotated: invisible to the page. */
        public String hidden() {
            return "hidden";
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setFitsSystemWindows(true);
        TextView header = new TextView(this);
        header.setText("WebView test");
        header.setTextColor(Color.WHITE);
        header.setTextSize(20);
        header.setGravity(Gravity.CENTER);
        header.setBackgroundColor(HEADER);
        int h = (int) (64 * getResources().getDisplayMetrics().density);
        root.addView(header, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, h));
        mWeb = new WebView(this);
        root.addView(mWeb, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(root);

        mWeb.getSettings().setJavaScriptEnabled(true);
        mWeb.getSettings().setDomStorageEnabled(true);
        mWeb.addJavascriptInterface(new Bridge(), "Android");
        report("user-agent " + mWeb.getSettings().getUserAgentString());
        mWeb.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onConsoleMessage(ConsoleMessage m) {
                report("console " + m.messageLevel() + " " + m.message() + " @" + m.lineNumber());
                return true;
            }

            @Override
            public void onReceivedTitle(WebView view, String title) {
                report("title " + title);
            }
        });
        mWeb.setWebViewClient(new WebViewClient() {
            @Override
            public void onPageStarted(WebView view, String url, android.graphics.Bitmap icon) {
                report("started " + url);
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                report("finished " + url + " title=" + view.getTitle());
                next(url);
            }

            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                report("override " + request.getUrl());
                return false;
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request,
                    WebResourceError error) {
                report("error " + error.getErrorCode() + " " + request.getUrl());
            }
        });
        mWeb.loadUrl("file:///android_asset/index.html");
    }

    private void next(String url) {
        mFinished++;
        if (url.equals("file:///android_asset/index.html") && mFinished == 1) {
            mWeb.evaluateJavascript(
                    "document.getElementById('greeting').textContent + '|' + "
                            + "getComputedStyle(document.body).backgroundColor + '|' + "
                            + "typeof Android.hidden",
                    v -> {
                        report("eval " + v);
                        // A link the page follows.
                        mWeb.evaluateJavascript("document.getElementById('next').click()", null);
                    });
        } else if (url.equals("file:///android_asset/second.html")) {
            report("can-go-back " + mWeb.canGoBack());
            mWeb.goBack();
        } else if (url.equals("file:///android_asset/index.html")) {
            report("back-done");
            mWeb.loadDataWithBaseURL("file:///android_asset/",
                    "<html><head><title>Data page</title><link rel=stylesheet href=style.css>"
                            + "</head><body><p id=greeting>data</p>"
                            + "<input id=field oninput=\"Android.done('typed ' + this.value)\">"
                            + "</body></html>",
                    "text/html", "utf-8", null);
        } else if (url.equals("file:///android_asset/")) {
            CookieManager cm = CookieManager.getInstance();
            cm.setCookie("https://example.invalid/", "flavor=mint", ok -> {
                report("cookie-set " + ok);
                report("cookie " + cm.getCookie("https://example.invalid/page"));
                report("all-done");
                // Keys typed into the page go to its focused field.
                mWeb.evaluateJavascript("var f = document.getElementById('field'); f.focus(); "
                        + "var r = f.getBoundingClientRect(); "
                        + "document.activeElement.id + ' ' + Math.round((r.left + r.width / 2) "
                        + "* devicePixelRatio) + ' ' + Math.round((r.top + r.height / 2) "
                        + "* devicePixelRatio)", v -> report("focused " + v));
            });
        }
    }

    @Override
    protected void onDestroy() {
        if (mWeb != null) mWeb.destroy();
        super.onDestroy();
    }
}
