package org.andruna.server;

import android.app.ContentProviderHolder;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.pm.ApplicationInfo;
import android.content.pm.ProviderInfo;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.Process;
import android.provider.Settings;
import android.util.Slog;

/**
 * The {@code settings} provider: Settings.System, Secure, Global and Config
 * (DeviceConfig) through {@code call}. No setting has a value yet, so every
 * read answers "not set" and callers use their defaults, as for a setting a
 * device never wrote. Writes are refused (nothing stores them yet).
 */
public final class SettingsProvider extends ContentProvider {
    public static final String AUTHORITY = Settings.AUTHORITY;
    private static final String TAG = "AndrunaSettings";
    private static final String PACKAGE = "com.android.providers.settings";

    private final ContentProviderHolder mHolder;

    public SettingsProvider() {
        ApplicationInfo ai = new ApplicationInfo();
        ai.packageName = PACKAGE;
        ai.uid = Process.SYSTEM_UID;
        ai.processName = "system";
        ai.flags = ApplicationInfo.FLAG_SYSTEM;
        ProviderInfo pi = new ProviderInfo();
        pi.authority = AUTHORITY;
        pi.name = PACKAGE + ".SettingsProvider";
        pi.packageName = PACKAGE;
        pi.applicationInfo = ai;
        pi.exported = true;
        pi.multiprocess = false;
        attachInfo(null, pi);
        mHolder = new ContentProviderHolder(pi);
        mHolder.provider = getIContentProvider();
        mHolder.noReleaseNeeded = true;
    }

    public ContentProviderHolder holder() {
        return mHolder;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public Bundle call(String method, String arg, Bundle extras) {
        if (method != null && method.startsWith("GET_")) {
            // Present but empty: the setting is not set.
            Bundle b = new Bundle();
            b.putString(Settings.NameValueTable.VALUE, null);
            return b;
        }
        if (method != null && method.startsWith("LIST_")) {
            return new Bundle();
        }
        Slog.w(TAG, "settings call " + method + " " + arg + " refused: settings are read-only");
        return null;
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs,
            String sortOrder) {
        return null;
    }

    @Override
    public String getType(Uri uri) {
        return null;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
