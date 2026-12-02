package org.andruna.server;

import android.app.PendingIntent;
import android.location.Criteria;
import android.location.ILocationListener;
import android.location.ILocationManager;
import android.location.LastLocationRequest;
import android.location.Location;
import android.location.LocationRequest;
import android.location.provider.ProviderProperties;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedILocationManager;

import java.util.List;

/**
 * {@code location}: a device with location turned off and no location
 * providers. Windows' location service is not connected yet (the
 * permission and privacy prompt it needs are a later phase), so Andruna
 * says so rather than inventing a position: no providers, location
 * disabled, no last location. Asking for updates from a provider is
 * refused with Android's own IllegalArgumentException for a provider that
 * does not exist.
 *
 * <p>Implemented: getAllProviders, getProviders, getBestProvider,
 * hasProvider, getProviderProperties, isProviderEnabledForUser,
 * isLocationEnabledForUser, isAdasGnssLocationEnabledForUser,
 * isAutomotiveGnssSuspended, getLastLocation, registerLocationListener,
 * registerLocationPendingIntent, unregisterLocationListener,
 * unregisterLocationPendingIntent, getGnssYearOfHardware,
 * getGnssHardwareModelName. Other methods: Android's unsupported path.
 */
public final class LocationManagerService extends UnsupportedILocationManager {
    public static final String NAME = "location";

    private final Coverage mCoverage;

    public LocationManagerService() {
        super(Permissions.Enforcer.INSTANCE);
        mCoverage = new Coverage(NAME, getClass(), ILocationManager.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    private static IllegalArgumentException noProvider(String provider) {
        return new IllegalArgumentException("provider \"" + provider + "\" does not exist");
    }

    @Override
    public List<String> getAllProviders() {
        return List.of();
    }

    @Override
    public List<String> getProviders(Criteria criteria, boolean enabledOnly) {
        return List.of();
    }

    @Override
    public String getBestProvider(Criteria criteria, boolean enabledOnly) {
        return null;
    }

    @Override
    public boolean hasProvider(String provider) {
        return false;
    }

    @Override
    public ProviderProperties getProviderProperties(String provider) {
        throw noProvider(provider);
    }

    @Override
    public boolean isProviderEnabledForUser(String provider, int userId) {
        return false;
    }

    @Override
    public boolean isLocationEnabledForUser(int userId) {
        return false;
    }

    @Override
    public boolean isAdasGnssLocationEnabledForUser(int userId) {
        return false;
    }

    @Override
    public boolean isAutomotiveGnssSuspended() {
        return false;
    }

    @Override
    public Location getLastLocation(String provider, LastLocationRequest request,
            String packageName, String attributionTag) {
        return null;
    }

    @Override
    public void registerLocationListener(String provider, LocationRequest request,
            ILocationListener listener, String packageName, String attributionTag,
            String listenerId) {
        throw noProvider(provider);
    }

    @Override
    public void registerLocationPendingIntent(String provider, LocationRequest request,
            PendingIntent pendingIntent, String packageName, String attributionTag) {
        throw noProvider(provider);
    }

    @Override
    public void unregisterLocationListener(ILocationListener listener) {
    }

    @Override
    public void unregisterLocationPendingIntent(PendingIntent pendingIntent) {
    }

    @Override
    public int getGnssYearOfHardware() {
        return 0;
    }

    @Override
    public String getGnssHardwareModelName() {
        return null;
    }
}
