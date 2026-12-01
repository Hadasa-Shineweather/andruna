package org.andruna.clipfiles;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.util.Log;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;

/**
 * The clipboard and the file picker from an app (ADR 0073, ADR 0074): in
 * onCreate it copies Hebrew text with ClipboardManager and pastes it back,
 * then asks for a text document with ACTION_OPEN_DOCUMENT. The picker's
 * result arrives in onActivityResult; the document is read through the
 * ContentResolver and the activity finishes. Each step is a warning in the
 * log (sysd logs it with the host's standard error), starting with
 * "clipfiles: ".
 *
 * <p>The activity shows no window (Theme.NoDisplay). It targets API 22, so
 * it may stay unfinished after onResume while it waits for the picker.
 */
public class MainActivity extends Activity {
    private static final String TAG = "ClipFiles";
    static final String HEBREW = "שלום, עולם";
    private static final int PICK = 7;

    private static void say(String s) {
        System.out.println("clipfiles: " + s);
        System.out.flush();
        // Warnings reach the host's standard error, which sysd logs (an app's
        // System.out goes to the log, where information lines stay).
        Log.w(TAG, "clipfiles: " + s);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        try {
            ClipboardManager cm = getSystemService(ClipboardManager.class);
            cm.setPrimaryClip(ClipData.newPlainText("andruna", HEBREW));
            say("clip set");
            ClipData c = cm.getPrimaryClip();
            CharSequence text = c != null && c.getItemCount() > 0 ? c.getItemAt(0).getText() : null;
            say("clip got " + (text != null ? text : "null"));
            say("clip has " + cm.hasPrimaryClip());
        } catch (RuntimeException e) {
            say("clip failed " + e);
        }
        Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("text/plain");
        try {
            startActivityForResult(pick, PICK);
            say("picker started");
        } catch (RuntimeException e) {
            say("picker failed " + e);
            finish();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        say("onResume");
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        Uri uri = data != null ? data.getData() : null;
        say("picker result " + requestCode + " " + resultCode + " " + (uri != null ? uri : "-"));
        if (resultCode == RESULT_OK && uri != null) {
            try (InputStream in = getContentResolver().openInputStream(uri)) {
                ByteArrayOutputStream b = new ByteArrayOutputStream();
                byte[] buf = new byte[4096];
                int n;
                while ((n = in.read(buf)) > 0) {
                    b.write(buf, 0, n);
                }
                say("document " + new String(b.toByteArray(), StandardCharsets.UTF_8));
            } catch (Exception e) {
                say("document failed " + e);
            }
        }
        finish();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        say("onDestroy");
    }
}
