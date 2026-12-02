package org.andruna.server;

import android.content.pm.ParceledListSlice;
import android.net.DhcpInfo;
import android.net.wifi.IWifiManager;
import android.net.wifi.WifiInfo;
import android.net.wifi.WifiManager;
import android.os.Bundle;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.WorkSource;

import org.andruna.server.gen.UnsupportedIWifiManager;

import java.net.Inet4Address;
import java.net.InetAddress;
import java.util.Collections;
import java.util.HashMap;
import java.util.Map;

/**
 * {@code wifi} (ADR 0124): the PC's Wi-Fi adapter as Windows reports it to
 * sysd ({@code wifi} control line, at the system server's start). Wi-Fi is
 * Windows' to manage: apps see its state and cannot change it.
 *
 * <ul>
 *   <li>State: enabled when the adapter is connected; unknown when an
 *       adapter is present but not connected (Andruna does not read the
 *       radio state); disabled without an adapter.
 *   <li>Connection info: the adapter's IPv4 address; the SSID and BSSID
 *       are redacted (WifiManager.UNKNOWN_SSID, the default MAC) and the
 *       signal is invalid, as Android answers an app without location
 *       access; no network id. Andruna does not read them from Windows.
 *   <li>Scans: none (startScan false, no results); no configured networks.
 *   <li>Wi-Fi locks: accepted and tracked per token until released or the
 *       holder dies; Windows keeps the adapter's power state.
 *   <li>setWifiEnabled: false (apps targeting Q and later get false on
 *       Android too; Windows owns the radio).
 * </ul>
 *
 * <p>Other methods: Android's unsupported path ({@link Coverage}).
 */
public final class WifiService extends UnsupportedIWifiManager {
    public static final String NAME = "wifi";

    private final Control mControl;
    private final Coverage mCoverage;
    private final Map<IBinder, IBinder.DeathRecipient> mLocks = new HashMap<>();

    public WifiService(Control control) {
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), IWifiManager.Stub.class);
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

    private Control.WifiSpec wifi() {
        Control.WifiSpec w = mControl.wifi();
        return w != null ? w : new Control.WifiSpec("absent", null);
    }

    @Override
    public int getWifiEnabledState() {
        switch (wifi().link) {
            case "connected":
                return WifiManager.WIFI_STATE_ENABLED;
            case "disconnected":
                return WifiManager.WIFI_STATE_UNKNOWN;
            default:
                return WifiManager.WIFI_STATE_DISABLED;
        }
    }

    @Override
    public boolean setWifiEnabled(String packageName, boolean enable) {
        return false;
    }

    @Override
    public WifiInfo getConnectionInfo(String callingPackage, String callingFeatureId) {
        WifiInfo.Builder b = new WifiInfo.Builder();
        b.setRssi(WifiInfo.INVALID_RSSI);
        b.setNetworkId(-1);
        Control.WifiSpec w = wifi();
        if (w.link.equals("connected") && w.ipv4 != null) {
            try {
                InetAddress a = InetAddress.getByName(w.ipv4);
                if (a instanceof Inet4Address) {
                    b.setIpAddress(a.getAddress());
                }
            } catch (java.net.UnknownHostException e) {
                // Not a numeric address: no address.
            }
        }
        return b.build();
    }

    @Override
    public DhcpInfo getDhcpInfo(String packageName) {
        DhcpInfo d = new DhcpInfo();
        Control.WifiSpec w = wifi();
        if (w.link.equals("connected") && w.ipv4 != null) {
            try {
                byte[] a = InetAddress.getByName(w.ipv4).getAddress();
                // DhcpInfo holds addresses little-endian, as Android does.
                d.ipAddress = (a[0] & 0xff) | (a[1] & 0xff) << 8 | (a[2] & 0xff) << 16
                        | (a[3] & 0xff) << 24;
            } catch (java.net.UnknownHostException e) {
                // No address.
            }
        }
        return d;
    }

    @Override
    public boolean startScan(String packageName, String featureId) {
        return false;
    }

    @Override
    public ParceledListSlice getScanResults(String callingPackage, String callingFeatureId) {
        return new ParceledListSlice<>(Collections.emptyList());
    }

    @Override
    public ParceledListSlice getConfiguredNetworks(String packageName, String featureId,
            boolean callerNetworksOnly) {
        return new ParceledListSlice<>(Collections.emptyList());
    }

    @Override
    public boolean isScanAlwaysAvailable() {
        return false;
    }

    @Override
    public boolean acquireWifiLock(IBinder lock, int lockType, String tag, WorkSource ws,
            String packageName, Bundle extras) {
        if (lock == null) {
            throw new IllegalArgumentException("lock must not be null");
        }
        IBinder.DeathRecipient r = () -> {
            synchronized (mLocks) {
                mLocks.remove(lock);
            }
        };
        synchronized (mLocks) {
            try {
                lock.linkToDeath(r, 0);
            } catch (RemoteException e) {
                return false;
            }
            IBinder.DeathRecipient old = mLocks.put(lock, r);
            if (old != null) {
                lock.unlinkToDeath(old, 0);
            }
        }
        return true;
    }

    @Override
    public void updateWifiLockWorkSource(IBinder lock, WorkSource ws, String packageName,
            Bundle extras) {
    }

    @Override
    public boolean releaseWifiLock(IBinder lock) {
        synchronized (mLocks) {
            IBinder.DeathRecipient r = mLocks.remove(lock);
            if (r == null) {
                return false;
            }
            lock.unlinkToDeath(r, 0);
            return true;
        }
    }

    /** Held Wi-Fi locks (tests and dumps). */
    public int heldLocks() {
        synchronized (mLocks) {
            return mLocks.size();
        }
    }
}
