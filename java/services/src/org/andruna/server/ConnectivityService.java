package org.andruna.server;

import android.net.ConnectivityManager;
import android.net.IConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkInfo;
import android.net.NetworkRequest;
import android.net.ProxyInfo;
import android.os.Bundle;
import android.os.IBinder;
import android.os.Message;
import android.os.Messenger;
import android.os.Parcel;
import android.os.RemoteException;
import android.util.Slog;

import java.util.HashMap;
import java.util.Map;

import org.andruna.server.gen.UnsupportedIConnectivityManager;

/**
 * {@code connectivity}: the PC's network as Windows reports it to sysd
 * (sysd's {@code network} control line, ADR 0095). Apps share Windows'
 * network: there is one default network when Windows has one, with the
 * transport of the interface Windows routes internet traffic through,
 * INTERNET always and VALIDATED only when Windows reports internet access,
 * NOT_METERED and NOT_ROAMING as Windows' connection cost says. The
 * proxy is Windows' (sysd's {@code proxy} line, ADR 0148): a direct proxy
 * with its exclusion list, or a PAC proxy that {@link ProxyService}
 * resolves; changes to it are followed. The network state is the one at
 * the system server's start; its changes are not followed yet.
 *
 * <p>Implemented: getActiveNetwork, getActiveNetworkForUid,
 * getActiveNetworkInfo, getActiveNetworkInfoForUid, getNetworkInfo,
 * getNetworkInfoForUid, getAllNetworkInfo, getNetworkForType,
 * getAllNetworks, isNetworkSupported, getNetworkCapabilities,
 * isActiveNetworkMetered, getProxyForNetwork, getGlobalProxy,
 * getEnabledConnectivityManagerFeatures (none), and network callbacks:
 * requestNetwork, listenForNetwork, releaseNetworkRequest. A callback is
 * registered as on Android (the request is returned and kept until it is
 * released or its app's binder dies); when the default network satisfies
 * it, the app gets {@code onAvailable} with the network's capabilities
 * at once, as ConnectivityService answers a request it can satisfy.
 * Changes are not followed (the network is the one at the system server's
 * start), so no later callback comes. Every other method: Android's
 * unsupported path.
 */
public final class ConnectivityService extends UnsupportedIConnectivityManager {
    public static final String NAME = "connectivity";
    /** The default network's id (Android's network ids start at 100). */
    static final int NET_ID = 100;

    private final Control mControl;
    private final Coverage mCoverage;
    /** Registered callbacks by request id. */
    private final Map<Integer, NetworkRequest> mRequests = new HashMap<>();
    private int mNextRequestId = 1;

    public ConnectivityService(Control control) {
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

    /**
     * The ConnectivityManager features the service turns on: none. They
     * are optimizations of Android's own connectivity service
     * (FEATURE_USE_DECLARED_METHODS_FOR_CALLBACKS,
     * FEATURE_QUEUE_NETWORK_AGENT_EVENTS_IN_SYSTEM_SERVER) and network
     * slicing, which this service does not do; with none, the manager
     * keeps its default behavior.
     */
    @Override
    public long getEnabledConnectivityManagerFeatures() {
        return 0L;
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
    public NetworkRequest requestNetwork(int asUid, NetworkCapabilities need, int reqType,
            Messenger messenger, int timeoutMs, IBinder binder, int legacyType, int callbackFlags,
            String callingPackageName, String callingAttributionTag, int declaredMethodsFlag) {
        return register(need, NetworkRequest.Type.values()[reqType], legacyType, messenger, binder);
    }

    @Override
    public NetworkRequest listenForNetwork(NetworkCapabilities need, Messenger messenger,
            IBinder binder, int callbackFlags, String callingPackageName,
            String callingAttributionTag, int declaredMethodsFlag) {
        return register(need, NetworkRequest.Type.LISTEN, ConnectivityManager.TYPE_NONE,
                messenger, binder);
    }

    @Override
    public void releaseNetworkRequest(NetworkRequest request) {
        if (request == null) {
            throw new NullPointerException("request");
        }
        synchronized (mRequests) {
            mRequests.remove(request.requestId);
        }
    }

    private NetworkRequest register(NetworkCapabilities need, NetworkRequest.Type type,
            int legacyType, Messenger messenger, IBinder binder) {
        NetworkRequest request;
        synchronized (mRequests) {
            int id = mNextRequestId++;
            request = new NetworkRequest(
                    need != null ? new NetworkCapabilities(need) : new NetworkCapabilities(),
                    legacyType, id, type);
            mRequests.put(id, request);
        }
        if (binder != null) {
            try {
                binder.linkToDeath(() -> releaseNetworkRequest(request), 0);
            } catch (RemoteException e) {
                releaseNetworkRequest(request);
                return request;
            }
        }
        // The default network, when it satisfies the request (a default
        // request's capabilities are the default network's).
        Network network = getActiveNetwork();
        NetworkCapabilities caps = network != null
                ? getNetworkCapabilities(network, null, null) : null;
        boolean wantsDefault = type == NetworkRequest.Type.TRACK_DEFAULT
                || type == NetworkRequest.Type.TRACK_SYSTEM_DEFAULT;
        if (caps != null && messenger != null
                && (wantsDefault || need == null || need.satisfiedByNetworkCapabilities(caps))) {
            Bundle b = new Bundle();
            b.putParcelable(NetworkRequest.class.getSimpleName(), request);
            b.putParcelable(Network.class.getSimpleName(), network);
            b.putParcelable(NetworkCapabilities.class.getSimpleName(), caps);
            b.putParcelable(LinkProperties.class.getSimpleName(), new LinkProperties());
            Message m = Message.obtain();
            m.what = ConnectivityManager.CALLBACK_AVAILABLE;
            m.arg1 = 0; // not blocked
            m.setData(b);
            try {
                messenger.send(m);
            } catch (RemoteException e) {
                Slog.w("AndrunaConnectivity", "the app is gone before its callback: " + e);
            }
        }
        return request;
    }

    @Override
    public boolean isActiveNetworkMetered() {
        Control.NetworkSpec n = connected();
        // No network: Android answers true (treat as metered).
        return n == null || n.metered;
    }

    /** Android's ProxyInfo for sysd's proxy line; null for none. */
    static ProxyInfo proxyInfo(Control.ProxySpec p) {
        if (p == null) {
            return null;
        }
        if (p.pac != null) {
            return ProxyInfo.buildPacProxy(android.net.Uri.parse(p.pac));
        }
        if (p.host != null && p.port > 0) {
            return ProxyInfo.buildDirectProxy(p.host, p.port, java.util.Arrays.asList(p.exclusions));
        }
        return null;
    }

    @Override
    public ProxyInfo getProxyForNetwork(Network network) {
        // The default network's (and the global) proxy: Windows'.
        if (network != null && !isDefault(network)) {
            return null;
        }
        return proxyInfo(mControl.proxy());
    }

    @Override
    public ProxyInfo getGlobalProxy() {
        return proxyInfo(mControl.proxy());
    }
}
