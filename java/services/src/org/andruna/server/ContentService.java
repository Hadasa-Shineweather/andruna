package org.andruna.server;

import android.content.ContentResolver;
import android.content.IContentService;
import android.database.IContentObserver;
import android.net.Uri;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.UserHandle;
import android.util.Slog;

import org.andruna.server.gen.UnsupportedIContentService;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * {@code content}: content observers. Apps register observers for URIs and
 * notify changes (ContentResolver.registerContentObserver, notifyChange);
 * the service delivers each change to the observers whose URI it matches,
 * with the rules of Android's ContentService: an observer of the changed
 * URI or of a URI below it is notified, an observer of a URI above it only
 * when it asked for descendants (and the sender did not ask to skip those).
 *
 * <p>Implemented: registerContentObserver, unregisterContentObserver,
 * notifyChange. Sync adapters (requestSync, getSyncAutomatically and the
 * others) are Android's unsupported path: there are no accounts.
 */
public final class ContentService extends UnsupportedIContentService {
    public static final String NAME = "content";
    private static final String TAG = "AndrunaContentService";

    private static final class Entry {
        final IContentObserver observer;
        final List<String> segments;
        final boolean descendants;
        final int userHandle;
        final IBinder.DeathRecipient death;

        Entry(IContentObserver observer, List<String> segments, boolean descendants,
                int userHandle, IBinder.DeathRecipient death) {
            this.observer = observer;
            this.segments = segments;
            this.descendants = descendants;
            this.userHandle = userHandle;
            this.death = death;
        }
    }

    private final Coverage mCoverage;
    private final List<Entry> mObservers = new ArrayList<>();

    public ContentService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), IContentService.Stub.class);
    }

    public Coverage coverage() {
        return mCoverage;
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    /** USER_CURRENT and USER_CURRENT_OR_SELF are user 0, the only user. */
    private static int user(int userHandle) {
        return userHandle == UserHandle.USER_CURRENT
                || userHandle == UserHandle.USER_CURRENT_OR_SELF ? Packages.USER : userHandle;
    }

    /** The authority and the path segments of {@code uri}. */
    static List<String> segments(Uri uri) {
        List<String> s = new ArrayList<>();
        s.add(uri.getAuthority() != null ? uri.getAuthority() : "");
        s.addAll(uri.getPathSegments());
        return s;
    }

    static boolean prefix(List<String> a, List<String> b) {
        if (a.size() > b.size()) {
            return false;
        }
        for (int i = 0; i < a.size(); i++) {
            if (!a.get(i).equals(b.get(i))) {
                return false;
            }
        }
        return true;
    }

    /**
     * Whether an observer of {@code observed} (with {@code descendants})
     * is told about a change of {@code changed}, as ContentService's
     * observer tree decides.
     */
    static boolean matches(List<String> observed, boolean descendants, List<String> changed,
            int flags) {
        boolean skipDescendants = (flags & ContentResolver.NOTIFY_SKIP_NOTIFY_FOR_DESCENDANTS) != 0;
        if (prefix(changed, observed)) {
            // The changed URI itself or one above the observer's.
            return !(skipDescendants && descendants);
        }
        if (prefix(observed, changed)) {
            // The observer's URI is above the changed one.
            return descendants;
        }
        return false;
    }

    @Override
    public void registerContentObserver(Uri uri, boolean notifyForDescendants,
            IContentObserver observer, int userHandle, int targetSdkVersion) {
        if (uri == null || observer == null) {
            throw new IllegalArgumentException("uri and observer must not be null");
        }
        final IBinder b = observer.asBinder();
        IBinder.DeathRecipient death = () -> remove(b);
        try {
            b.linkToDeath(death, 0);
        } catch (RemoteException e) {
            return; // the observer's process is gone
        }
        synchronized (mObservers) {
            mObservers.add(new Entry(observer, segments(uri), notifyForDescendants,
                    user(userHandle), death));
        }
    }

    private void remove(IBinder b) {
        synchronized (mObservers) {
            for (int i = mObservers.size() - 1; i >= 0; i--) {
                Entry e = mObservers.get(i);
                if (e.observer.asBinder() == b) {
                    b.unlinkToDeath(e.death, 0);
                    mObservers.remove(i);
                }
            }
        }
    }

    @Override
    public void unregisterContentObserver(IContentObserver observer) {
        if (observer == null) {
            throw new IllegalArgumentException("observer must not be null");
        }
        remove(observer.asBinder());
    }

    @Override
    public void notifyChange(Uri[] uris, IContentObserver observer,
            boolean observerWantsSelfNotifications, int flags, int userHandle,
            int targetSdkVersion, String callingPackage) {
        if (uris == null) {
            return;
        }
        IBinder sender = observer != null ? observer.asBinder() : null;
        userHandle = user(userHandle);
        // Each observer once, with the URIs it is told about.
        Map<Entry, List<Uri>> calls = new LinkedHashMap<>();
        synchronized (mObservers) {
            for (Uri uri : uris) {
                List<String> changed = segments(uri);
                for (Entry e : mObservers) {
                    boolean self = e.observer.asBinder() == sender;
                    if (self && !observerWantsSelfNotifications) {
                        continue;
                    }
                    if (userHandle != UserHandle.USER_ALL && e.userHandle != UserHandle.USER_ALL
                            && e.userHandle != userHandle) {
                        continue;
                    }
                    if (matches(e.segments, e.descendants, changed, flags)) {
                        calls.computeIfAbsent(e, k -> new ArrayList<>()).add(uri);
                    }
                }
            }
        }
        for (Map.Entry<Entry, List<Uri>> c : calls.entrySet()) {
            Entry e = c.getKey();
            try {
                e.observer.onChangeEtc(e.observer.asBinder() == sender,
                        c.getValue().toArray(new Uri[0]), flags, userHandle);
            } catch (RemoteException ex) {
                Slog.w(TAG, "observer gone", ex);
                remove(e.observer.asBinder());
            }
        }
    }
}
