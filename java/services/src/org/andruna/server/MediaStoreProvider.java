package org.andruna.server;

import android.app.ContentProviderHolder;
import android.content.AttributionSource;
import android.content.ContentProviderNative;
import android.content.ContentProviderOperation;
import android.content.ContentProviderResult;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.content.pm.ProviderInfo;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Binder;
import android.os.Bundle;
import android.os.ICancellationSignal;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.os.RemoteCallback;
import android.provider.BaseColumns;

import java.io.FileNotFoundException;
import java.util.ArrayList;

/**
 * The media store ({@code media}, MediaStore.AUTHORITY), empty (ADR 0128).
 *
 * <p>Andruna has no shared storage across apps yet (each app's primary
 * volume is in its own data, ADR 0146), so there are no media files to index:
 * the store answers as Android's MediaProvider does on a device with no
 * media. A query returns no rows, with the columns asked for (or
 * {@code _id}); MediaStore's version is a fixed string and its generation
 * 0; inserting a media item is refused as on a volume that is not
 * mounted ({@code insert} returns null), updates and deletes change
 * nothing. Files are never opened. When shared storage comes (D-19), this
 * provider is where the user's media becomes visible, through sysd
 * (04-security.md: MediaStore is served by sysd).
 */
public final class MediaStoreProvider extends ContentProviderNative implements SystemProvider {
    private static final String PACKAGE = "com.android.providers.media.module";
    /** MediaStore.AUTHORITY, GET_VERSION_CALL and GET_GENERATION_CALL. */
    static final String AUTHORITY = "media";
    static final String GET_VERSION_CALL = "get_version";
    static final String GET_GENERATION_CALL = "get_generation";
    /** What MediaStore.getVersion returns: no media has been scanned. */
    static final String VERSION = "andruna-empty-1";

    private final ContentProviderHolder mHolder;

    public MediaStoreProvider() {
        ApplicationInfo ai = new ApplicationInfo();
        ai.packageName = PACKAGE;
        ai.uid = Process.SYSTEM_UID;
        ai.processName = "system";
        ai.flags = ApplicationInfo.FLAG_SYSTEM;
        ProviderInfo pi = new ProviderInfo();
        pi.authority = AUTHORITY;
        pi.name = getClass().getName();
        pi.packageName = PACKAGE;
        pi.applicationInfo = ai;
        pi.exported = true;
        pi.grantUriPermissions = true;
        pi.multiprocess = false;
        mHolder = new ContentProviderHolder(pi);
        mHolder.provider = this;
        mHolder.noReleaseNeeded = true;
    }

    @Override
    public ContentProviderHolder holder() {
        return mHolder;
    }

    @Override
    public String authority() {
        return AUTHORITY;
    }

    @Override
    public String getProviderName() {
        return AUTHORITY;
    }

    /** The empty result of a query: the asked columns, no rows. */
    static Cursor empty(String[] projection) {
        return new MatrixCursor(projection != null && projection.length > 0
                ? projection : new String[] {BaseColumns._ID});
    }

    @Override
    public Cursor query(AttributionSource as, Uri uri, String[] projection, Bundle queryArgs,
            ICancellationSignal signal) {
        return empty(projection);
    }

    @Override
    public Bundle call(AttributionSource as, String authority, String method, String arg,
            Bundle extras) {
        Bundle out = new Bundle();
        switch (method) {
            case GET_VERSION_CALL:
                out.putString(Intent.EXTRA_TEXT, VERSION);
                return out;
            case GET_GENERATION_CALL:
                out.putLong(Intent.EXTRA_INDEX, 0);
                return out;
            default:
                Missing.count(Binder.getCallingUid(), "media.call." + method);
                return null;
        }
    }

    @Override
    public Uri insert(AttributionSource as, Uri uri, ContentValues values, Bundle extras) {
        // No volume to put it on.
        return null;
    }

    @Override
    public int bulkInsert(AttributionSource as, Uri uri, ContentValues[] values) {
        return 0;
    }

    @Override
    public int delete(AttributionSource as, Uri uri, Bundle extras) {
        return 0;
    }

    @Override
    public int update(AttributionSource as, Uri uri, ContentValues values, Bundle extras) {
        return 0;
    }

    @Override
    public ContentProviderResult[] applyBatch(AttributionSource as, String authority,
            ArrayList<ContentProviderOperation> operations) {
        ContentProviderResult[] out = new ContentProviderResult[operations.size()];
        for (int i = 0; i < out.length; i++) {
            out[i] = new ContentProviderResult(0);
        }
        return out;
    }

    @Override
    public String getType(AttributionSource as, Uri uri) {
        return null;
    }

    @Override
    public void getTypeAsync(AttributionSource as, Uri uri, RemoteCallback callback) {
        Bundle b = new Bundle();
        b.putString(ContentResolver.REMOTE_CALLBACK_RESULT, null);
        callback.sendResult(b);
    }

    @Override
    public void getTypeAnonymousAsync(Uri uri, RemoteCallback callback) {
        getTypeAsync(null, uri, callback);
    }

    @Override
    public String[] getStreamTypes(AttributionSource as, Uri uri, String mimeTypeFilter) {
        return null;
    }

    @Override
    public ParcelFileDescriptor openFile(AttributionSource as, Uri uri, String mode,
            ICancellationSignal signal) throws FileNotFoundException {
        throw new FileNotFoundException("no media item " + uri);
    }

    @Override
    public AssetFileDescriptor openAssetFile(AttributionSource as, Uri uri, String mode,
            ICancellationSignal signal) throws FileNotFoundException {
        throw new FileNotFoundException("no media item " + uri);
    }

    @Override
    public AssetFileDescriptor openTypedAssetFile(AttributionSource as, Uri uri,
            String mimeTypeFilter, Bundle opts, ICancellationSignal signal)
            throws FileNotFoundException {
        throw new FileNotFoundException("no media item " + uri);
    }

    @Override
    public int checkUriPermission(AttributionSource as, Uri uri, int uid, int modeFlags) {
        return PackageManager.PERMISSION_DENIED;
    }

    @Override
    public ICancellationSignal createCancellationSignal() {
        return null;
    }

    @Override
    public Uri canonicalize(AttributionSource as, Uri uri) {
        return null;
    }

    @Override
    public void canonicalizeAsync(AttributionSource as, Uri uri, RemoteCallback callback) {
        Bundle b = new Bundle();
        b.putParcelable(ContentResolver.REMOTE_CALLBACK_RESULT, null);
        callback.sendResult(b);
    }

    @Override
    public Uri uncanonicalize(AttributionSource as, Uri uri) {
        return uri;
    }

    @Override
    public void uncanonicalizeAsync(AttributionSource as, Uri uri, RemoteCallback callback) {
        Bundle b = new Bundle();
        b.putParcelable(ContentResolver.REMOTE_CALLBACK_RESULT, uri);
        callback.sendResult(b);
    }

    @Override
    public boolean refresh(AttributionSource as, Uri uri, Bundle extras,
            ICancellationSignal signal) {
        return false;
    }
}
