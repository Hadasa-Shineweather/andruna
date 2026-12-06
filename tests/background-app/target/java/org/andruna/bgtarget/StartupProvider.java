package org.andruna.bgtarget;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.view.Choreographer;

/**
 * Asks for Choreographer while the application is bound, as androidx's
 * InitializationProvider (profileinstaller) does, and waits for one frame.
 * The process runs without a window here: Choreographer still has a vsync
 * source, as on a device.
 */
public class StartupProvider extends ContentProvider {
    @Override
    public boolean onCreate() {
        Choreographer c = Choreographer.getInstance();
        MainActivity.report("choreographer");
        c.postFrameCallback(t -> MainActivity.report("frame"));
        return true;
    }

    @Override
    public Cursor query(Uri u, String[] p, String s, String[] a, String o) {
        return null;
    }

    @Override
    public String getType(Uri u) {
        return null;
    }

    @Override
    public Uri insert(Uri u, ContentValues v) {
        return null;
    }

    @Override
    public int delete(Uri u, String s, String[] a) {
        return 0;
    }

    @Override
    public int update(Uri u, ContentValues v, String s, String[] a) {
        return 0;
    }
}
