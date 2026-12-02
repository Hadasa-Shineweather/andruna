package org.andruna.server;

import android.app.ContentProviderHolder;

/**
 * A content provider the system server serves itself (the documents and
 * clipboard providers of sysd's data, the media store): its authority and
 * the holder {@code getContentProvider} returns.
 */
public interface SystemProvider {
    String authority();

    ContentProviderHolder holder();
}
