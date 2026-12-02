/*
 * The WebView's InputConnection (ADR 0116): IME text into the page.
 */
package org.andruna.webkit;

import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;

import org.json.JSONException;
import org.json.JSONObject;

/**
 * What the app's IME path (Android's InputMethodManager, fed by andruna's
 * input services from the Windows IME and committed characters) gives the
 * focused WebView: a composition becomes the page's IME composition
 * ({@code Input.imeSetComposition}), committed text becomes inserted text
 * ({@code Input.insertText}), so the page gets its composition and input
 * events as from a keyboard. Deletions are backspace and delete keys.
 */
final class WebInput extends BaseInputConnection {
    private final WebViewImpl mView;
    /** The composition the page shows, empty when none. */
    private CharSequence mComposing = "";

    WebInput(View target, WebViewImpl view) {
        super(target, false);
        mView = view;
    }

    private static JSONObject params(Object... kv) {
        JSONObject o = new JSONObject();
        try {
            for (int i = 0; i + 1 < kv.length; i += 2) o.put((String) kv[i], kv[i + 1]);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
        return o;
    }

    @Override
    public boolean commitText(CharSequence text, int newCursorPosition) {
        String t = text == null ? "" : text.toString();
        mComposing = "";
        // insertText replaces the page's composition, if there is one.
        mView.input("Input.insertText", params("text", t));
        return true;
    }

    @Override
    public boolean setComposingText(CharSequence text, int newCursorPosition) {
        String t = text == null ? "" : text.toString();
        mComposing = t;
        int caret = newCursorPosition > 0 ? t.length() : 0;
        mView.input("Input.imeSetComposition",
                params("text", t, "selectionStart", caret, "selectionEnd", caret));
        return true;
    }

    @Override
    public boolean finishComposingText() {
        if (mComposing.length() > 0) {
            String t = mComposing.toString();
            mComposing = "";
            mView.input("Input.insertText", params("text", t));
        }
        return true;
    }

    @Override
    public boolean deleteSurroundingText(int beforeLength, int afterLength) {
        for (int i = 0; i < beforeLength; i++) key(KeyEvent.KEYCODE_DEL);
        for (int i = 0; i < afterLength; i++) key(KeyEvent.KEYCODE_FORWARD_DEL);
        return true;
    }

    private void key(int code) {
        sendKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, code));
        sendKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, code));
    }

    @Override
    public boolean sendKeyEvent(KeyEvent event) {
        mView.dispatchKeyEvent(event);
        return true;
    }
}
