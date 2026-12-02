package org.andruna.server;

import android.content.ComponentName;
import android.os.Parcel;
import android.os.RemoteException;
import android.widget.RemoteViews;

import com.android.internal.appwidget.IAppWidgetService;

import org.andruna.server.gen.UnsupportedIAppWidgetService;

/**
 * {@code appwidget}: a device whose home screen hosts no app widgets.
 * Andruna has no widget host yet, so no widget of any provider is bound:
 * {@code getAppWidgetIds} is empty, updates for the (empty) set of ids
 * change nothing, and pinning a widget is not supported, which is what
 * Android answers when the launcher cannot pin. Apps that refresh their
 * widgets at start (todo lists, trackers) go on.
 *
 * <p>Implemented: getAppWidgetIds, getAppWidgetIdsForHost (none),
 * getAppWidgetInfo and getAppWidgetOptions (no widget has the id),
 * updateAppWidgetIds, partiallyUpdateAppWidgetIds, updateAppWidgetProvider,
 * notifyAppWidgetViewDataChanged, getInstalledProvidersForProfile (no host
 * lists providers), startListening (a host gets no widgets),
 * stopListening, isRequestPinAppWidgetSupported, requestPinAppWidget,
 * hasBindAppWidgetPermission, isBoundWidgetPackage (ADR 0122, ADR 0125).
 * Other methods:
 * Android's unsupported path.
 */
public final class AppWidgetService extends UnsupportedIAppWidgetService {
    public static final String NAME = "appwidget";

    private final Coverage mCoverage;

    public AppWidgetService() {
        mCoverage = new Coverage(NAME, getClass(), IAppWidgetService.Stub.class);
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
    public int[] getAppWidgetIds(ComponentName providerComponent) {
        return new int[0];
    }

    @Override
    public void updateAppWidgetIds(String callingPackage, int[] appWidgetIds, RemoteViews views) {
        // No widget is bound, so none of the ids is a widget of the caller.
    }

    @Override
    public void partiallyUpdateAppWidgetIds(String callingPackage, int[] appWidgetIds,
            RemoteViews views) {
    }

    @Override
    public void updateAppWidgetProvider(ComponentName provider, RemoteViews views) {
    }

    @Override
    public void notifyAppWidgetViewDataChanged(String packageName, int[] appWidgetIds,
            int viewId) {
    }

    @Override
    public boolean isRequestPinAppWidgetSupported(String packageName) {
        return false;
    }

    @Override
    public boolean requestPinAppWidget(String packageName, ComponentName providerComponent,
            android.os.Bundle extras, android.content.IntentSender resultIntent) {
        return false;
    }

    @Override
    public boolean hasBindAppWidgetPermission(String packageName, int userId) {
        return false;
    }

    @Override
    public boolean isBoundWidgetPackage(String packageName, int userId) {
        return false;
    }

    @Override
    public int[] getAppWidgetIdsForHost(String callingPackage, int hostId) {
        return new int[0];
    }

    @Override
    public android.appwidget.AppWidgetProviderInfo getAppWidgetInfo(String callingPackage,
            int appWidgetId) {
        return null;
    }

    @Override
    public android.os.Bundle getAppWidgetOptions(String callingPackage, int appWidgetId) {
        return null;
    }

    @Override
    public android.content.pm.ParceledListSlice getInstalledProvidersForProfile(int categoryFilter,
            int profileId, String packageName) {
        return new android.content.pm.ParceledListSlice<>(java.util.List.of());
    }

    @Override
    public android.content.pm.ParceledListSlice startListening(
            com.android.internal.appwidget.IAppWidgetHost host, String callingPackage,
            int hostId, int[] appWidgetIds) {
        return new android.content.pm.ParceledListSlice<>(java.util.List.of());
    }

    @Override
    public void stopListening(String callingPackage, int hostId) {
    }
}
