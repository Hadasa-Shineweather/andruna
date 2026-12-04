package org.andruna.webview;

import android.app.Activity;
import android.os.Bundle;
import android.webkit.JavascriptInterface;
import android.webkit.WebChromeClient;
import android.webkit.WebView;

/**
 * A WebView whose page covers itself with an HTML overlay that has a small
 * close button, as sites show their notices. The page reports where the
 * button is ("button x y", in the WebView's pixels) and every event a click
 * on it brings ("event pointerdown", ... "event click"); the click removes
 * the overlay and changes the title. The test clicks the button with the
 * real mouse.
 */
public class ClickActivity extends Activity {
    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        WebView web = new WebView(this);
        setContentView(web);
        web.getSettings().setJavaScriptEnabled(true);
        web.addJavascriptInterface(new Object() {
            @JavascriptInterface
            public void event(String what) {
                MainActivity.report("event " + what);
            }

            @JavascriptInterface
            public void button(int x, int y) {
                MainActivity.report("button " + x + " " + y);
            }
        }, "Android");
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onReceivedTitle(WebView view, String title) {
                MainActivity.report("title " + title);
            }
        });
        web.loadUrl("file:///android_asset/click.html");
    }

    @Override
    public void onWindowFocusChanged(boolean focus) {
        MainActivity.report("window-focus " + (focus ? 1 : 0));
    }
}
