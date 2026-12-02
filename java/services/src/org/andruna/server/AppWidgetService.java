package org.andruna.server;

import android.content.pm.ParceledListSlice;
import android.os.Binder;
import android.os.Parcel;
import android.os.Parcelable;
import android.os.RemoteException;

import com.android.internal.appwidget.IAppWidgetService;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.HashMap;
import java.util.Map;

/**
 * {@code appwidget}: the widget service of a device whose desktop hosts no
 * app widgets yet. Apps that update their widgets (AppWidgetManager) find
 * none placed, as on a phone where the user put none on the home screen:
 *
 * <ul>
 *   <li>getAppWidgetIds and getAppWidgetIdsForHost: no ids; getAppWidgetInfo
 *       and getAppWidgetOptions: none (no widget has the id)
 *   <li>updates of widgets or providers (updateAppWidgetIds,
 *       partiallyUpdateAppWidgetIds, updateAppWidgetProvider,
 *       notifyAppWidgetViewDataChanged) are accepted and change nothing,
 *       since no widget shows them
 *   <li>no host lists providers (getInstalledProvidersForProfile is empty),
 *       pinning is not supported, no package may bind widgets
 *   <li>a host that listens (startListening) gets no widgets
 * </ul>
 *
 * <p>Other methods: Android's unsupported path ({@link Coverage}).
 *
 * <p>Like {@link AudioService}, a plain Binder that reads and writes the
 * parcels of the generated proxy: IAppWidgetService names RemoteViews and
 * other types the methods here never touch.
 */
public final class AppWidgetService extends Binder {
    public static final String NAME = "appwidget";
    static final String DESCRIPTOR = "com.android.internal.appwidget.IAppWidgetService";
    private static final int RETURN = Parcelable.PARCELABLE_WRITE_RETURN_VALUE;

    private final Coverage mCoverage;
    private final Map<Integer, String> mNames = new HashMap<>();

    public AppWidgetService() {
        attachInterface(null, DESCRIPTOR);
        mCoverage = new Coverage(NAME, getClass(), IAppWidgetService.Stub.class);
        for (Field f : IAppWidgetService.Stub.class.getDeclaredFields()) {
            if (f.getName().startsWith("TRANSACTION_") && f.getType() == int.class
                    && Modifier.isStatic(f.getModifiers())) {
                try {
                    f.setAccessible(true);
                    mNames.put(f.getInt(null), f.getName().substring("TRANSACTION_".length()));
                } catch (IllegalAccessException e) {
                    throw new IllegalStateException(e);
                }
            }
        }
    }

    public Coverage coverage() {
        return mCoverage;
    }

    @Override
    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (code < FIRST_CALL_TRANSACTION || code > LAST_CALL_TRANSACTION) {
            return super.onTransact(code, data, reply, flags);
        }
        if (mCoverage.unsupported(code)) {
            return false;
        }
        data.enforceInterface(DESCRIPTOR);
        switch (mNames.get(code)) {
            case "getAppWidgetIds": getAppWidgetIds(data, reply); break;
            case "getAppWidgetIdsForHost": getAppWidgetIdsForHost(data, reply); break;
            case "getAppWidgetInfo": getAppWidgetInfo(data, reply); break;
            case "getAppWidgetOptions": getAppWidgetOptions(data, reply); break;
            case "updateAppWidgetIds": updateAppWidgetIds(data, reply); break;
            case "partiallyUpdateAppWidgetIds": partiallyUpdateAppWidgetIds(data, reply); break;
            case "updateAppWidgetProvider": updateAppWidgetProvider(data, reply); break;
            case "notifyAppWidgetViewDataChanged":
                notifyAppWidgetViewDataChanged(data, reply);
                break;
            case "getInstalledProvidersForProfile":
                getInstalledProvidersForProfile(data, reply);
                break;
            case "isRequestPinAppWidgetSupported": isRequestPinAppWidgetSupported(data, reply); break;
            case "hasBindAppWidgetPermission": hasBindAppWidgetPermission(data, reply); break;
            case "isBoundWidgetPackage": isBoundWidgetPackage(data, reply); break;
            case "startListening": startListening(data, reply); break;
            case "stopListening": stopListening(data, reply); break;
            default: return false;
        }
        return true;
    }

    public void getAppWidgetIds(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeIntArray(new int[0]);
    }

    public void getAppWidgetIdsForHost(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeIntArray(new int[0]);
    }

    public void getAppWidgetInfo(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeTypedObject(null, RETURN);
    }

    public void getAppWidgetOptions(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeTypedObject(null, RETURN);
    }

    public void updateAppWidgetIds(Parcel data, Parcel reply) {
        reply.writeNoException();
    }

    public void partiallyUpdateAppWidgetIds(Parcel data, Parcel reply) {
        reply.writeNoException();
    }

    public void updateAppWidgetProvider(Parcel data, Parcel reply) {
        reply.writeNoException();
    }

    public void notifyAppWidgetViewDataChanged(Parcel data, Parcel reply) {
        reply.writeNoException();
    }

    public void getInstalledProvidersForProfile(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeTypedObject(new ParceledListSlice<>(java.util.List.of()), RETURN);
    }

    public void isRequestPinAppWidgetSupported(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeBoolean(false);
    }

    public void hasBindAppWidgetPermission(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeBoolean(false);
    }

    public void isBoundWidgetPackage(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeBoolean(false);
    }

    public void startListening(Parcel data, Parcel reply) {
        reply.writeNoException();
        reply.writeTypedObject(new ParceledListSlice<>(java.util.List.of()), RETURN);
    }

    public void stopListening(Parcel data, Parcel reply) {
        reply.writeNoException();
    }
}
