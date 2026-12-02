package org.andruna.server;

import android.app.ISearchManager;
import android.app.SearchableInfo;
import android.content.ComponentName;
import android.content.pm.ResolveInfo;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedISearchManager;

import java.util.List;

/**
 * {@code search}: a device without a global search app and without
 * searchable activities registered. Android builds the searchable list
 * from every package's {@code android.app.searchable} metadata; Andruna
 * does not index it yet, so {@code getSearchableInfo} answers null, which
 * apps already handle for an activity that is not searchable (the search
 * view then works as a plain text field). See docs/plan/quality-debt.md.
 *
 * <p>Implemented: getSearchableInfo, getSearchablesInGlobalSearch,
 * getGlobalSearchActivities, getGlobalSearchActivity,
 * getWebSearchActivity. Other methods: Android's unsupported path.
 */
public final class SearchManagerService extends UnsupportedISearchManager {
    public static final String NAME = "search";

    private final Coverage mCoverage;

    public SearchManagerService() {
        mCoverage = new Coverage(NAME, getClass(), ISearchManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    @Override
    public SearchableInfo getSearchableInfo(ComponentName launchActivity) {
        return null;
    }

    @Override
    public List<SearchableInfo> getSearchablesInGlobalSearch() {
        return List.of();
    }

    @Override
    public List<ResolveInfo> getGlobalSearchActivities() {
        return List.of();
    }

    @Override
    public ComponentName getGlobalSearchActivity() {
        return null;
    }

    @Override
    public ComponentName getWebSearchActivity() {
        return null;
    }
}
