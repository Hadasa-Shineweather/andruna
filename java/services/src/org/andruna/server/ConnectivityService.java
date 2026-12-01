package org.andruna.server;

import android.net.ConnectivityManager;
import android.net.IConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkInfo;
import android.net.ProxyInfo;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIConnectivityManager;

/**
 * {@code connectivity}: the PC's network as Windows reports it to sysd
 * (sysd's {@code network} control line, ADR 0095). Apps share Windows'
 * network: there is one default network when Windows has one, with the
 * transport of the interface Windows routes internet traffic through,
 * INTERNET always and VALIDATED only when Windows reports internet access,
 * NOT_METERED and NOT_ROAMING as Windows' connection cost says. There is
 * no proxy (Windows' proxy settings are not passed on). The state is the
 * one at the system server's start; changes are not followed yet.
 *
 * <p>Implemented: getActiveNetwork, getActiveNetworkForUid,
 * getActiveNetworkInfo, getActiveNetworkInfoForUid, getNetworkInfo,
 * getNetworkInfoForUid, getAllNetworkInfo, getNetworkForType,
 * getAllNetworks, isNetworkSupported, getNetworkCapabilities,
 * isActiveNetworkMetered, getProxyForNetwork. Network callbacks
 * (requestNetwork, listenForNetwork) and every other method: Android's
 * unsupported path.
 */
public final class ConnectivityService extends UnsupportedIConnectivityManager {
    public static final String NAME = "connectivity";
    /** The default network's id (Android's network ids start at 100). */
    static final int NET_ID = 100;

    private final Control mControl;
    private final Coverage mCoverage;

    public ConnectivityService(Control control) {
        super(Permissions.Enforcer.INSTANCE);
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), IConnectivityManager.Stub.class);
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

    private Control.NetworkSpec connected() {
        Control.NetworkSpec n = mControl.network();
        return n != null && !n.level.equals("none") ? n : null;
    }

    /** The legacy type of the transport: TYPE_WIFI, TYPE_ETHERNET, or -1. */
    private static int legacyType(Control.NetworkSpec n) {
        switch (n.transport) {
            case "wifi":
                return ConnectivityManager.TYPE_WIFI;
            case "ethernet":
                return ConnectivityManager.TYPE_ETHERNET;
            default:
                return -1;
        }
    }

    private static boolean isDefault(Network network) {
        return network != null && network.getNetId() == NET_ID;
    }

    private NetworkInfo info(Control.NetworkSpec n) {
        int type = legacyType(n);
        if (type < 0) {
            // A transport Android has no legacy type for: no NetworkInfo,
            // as for such networks on Android.
            return null;
        }
        NetworkInfo ni = new NetworkInfo(type, 0, ConnectivityManager.getNetworkTypeName(type), "");
        ni.setDetailedState(NetworkInfo.DetailedState.CONNECTED, null, null);
        ni.setIsAvailable(true);
        ni.setRoaming(n.roaming);
        return ni;
    }

    @Override
    public Network getActiveNetwork() {
        return connected() != null ? new Network(NET_ID) : null;
    }

    @Override
    public Network getActiveNetworkForUid(int uid, boolean ignoreBlocked) {
        return getActiveNetwork();
    }

    @Override
    public NetworkInfo getActiveNetworkInfo() {
        Control.NetworkSpec n = connected();
        return n != null ? info(n) : null;
    }

    @Override
    public NetworkInfo getActiveNetworkInfoForUid(int uid, boolean ignoreBlocked) {
        return getActiveNetworkInfo();
    }

    @Override
    public NetworkInfo getNetworkInfo(int networkType) {
        Control.NetworkSpec n = connected();
        return n != null && legacyType(n) == networkType ? info(n) : null;
    }

    @Override
    public NetworkInfo getNetworkInfoForUid(Network network, int uid, boolean ignoreBlocked) {
        Control.NetworkSpec n = connected();
        return n != null && isDefault(network) ? info(n) : null;
    }

    @Override
    public NetworkInfo[] getAllNetworkInfo() {
        NetworkInfo ni = getActiveNetworkInfo();
        return ni != null ? new NetworkInfo[] {ni} : new NetworkInfo[0];
    }

    @Override
    public Network getNetworkForType(int networkType) {
        Control.NetworkSpec n = connected();
        return n != null && legacyType(n) == networkType ? new Network(NET_ID) : null;
    }

    @Override
    public Network[] getAllNetworks() {
        return connected() != null ? new Network[] {new Network(NET_ID)} : new Network[0];
    }

    @Override
    public boolean isNetworkSupported(int networkType) {
        return networkType == ConnectivityManager.TYPE_WIFI
                || networkType == ConnectivityManager.TYPE_ETHERNET;
    }

    @Override
    public NetworkCapabilities getNetworkCapabilities(Network network, String callingPackageName,
            String callingAttributionTag) {
        Control.NetworkSpec n = connected();
        if (n == null || !isDefault(network)) {
            return null;
        }
        NetworkCapabilities.Builder b = new NetworkCapabilities.Builder();
        if (n.transport.equals("wifi")) {
            b.addTransportType(NetworkCapabilities.TRANSPORT_WIFI);
        } else if (n.transport.equals("ethernet")) {
            b.addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET);
        }
        b.addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET);
        b.addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_SUSPENDED);
        b.addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_CONGESTED);
        b.addCapability(NetworkCapabilities.NET_CAPABILITY_FOREGROUND);
        if (n.level.equals("internet")) {
            b.addCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED);
        }
        if (!n.metered) {
            b.addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED);
        }
        if (!n.roaming) {
            b.addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_ROAMING);
        }
        return b.build();
    }

    @Override
    public boolean isActiveNetworkMetered() {
        Control.NetworkSpec n = connected();
        // No network: Android answers true (treat as metered).
        return n == null || n.metered;
    }

    @Override
    public ProxyInfo getProxyForNetwork(Network network) {
        // No proxy.
        return null;
    }
}
