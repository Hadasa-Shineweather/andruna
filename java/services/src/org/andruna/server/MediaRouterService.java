package org.andruna.server;

import android.media.IMediaRouterClient;
import android.media.IMediaRouterService;
import android.media.MediaRouterClientState;
import android.os.Parcel;
import android.os.RemoteException;

import org.andruna.server.gen.UnsupportedIMediaRouterService;

/**
 * {@code media_router} (ADR 0138): a device with no remote routes (no
 * Chromecast, no Wi-Fi displays, no Bluetooth audio routes reported here):
 * MediaRouter has its default route, the PC's own audio and display, and
 * nothing to discover. Clients register; their state has no routes;
 * discovery requests and route selections are accepted and change nothing.
 *
 * <p>Implemented: registerClientAsUser, unregisterClient, getState,
 * setDiscoveryRequest, isPlaybackActive, setSelectedRoute,
 * requestSetVolume, requestUpdateVolume, registerClientGroupId. Other
 * methods (MediaRouter2's): Android's unsupported path.
 */
public final class MediaRouterService extends UnsupportedIMediaRouterService {
    public static final String NAME = "media_router";

    private final Coverage mCoverage;

    public MediaRouterService() {
        mCoverage = new Coverage(NAME, getClass(), IMediaRouterService.Stub.class);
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
    public void registerClientAsUser(IMediaRouterClient client, String packageName, int userId) {
    }

    @Override
    public void unregisterClient(IMediaRouterClient client) {
    }

    @Override
    public MediaRouterClientState getState(IMediaRouterClient client) {
        return new MediaRouterClientState();
    }

    @Override
    public void setDiscoveryRequest(IMediaRouterClient client, int routeTypes,
            boolean activeScan) {
    }

    @Override
    public boolean isPlaybackActive(IMediaRouterClient client) {
        return false;
    }

    @Override
    public void setSelectedRoute(IMediaRouterClient client, String routeId, boolean explicit) {
    }

    @Override
    public void requestSetVolume(IMediaRouterClient client, String routeId, int volume) {
    }

    @Override
    public void requestUpdateVolume(IMediaRouterClient client, String routeId, int direction) {
    }

    @Override
    public void registerClientGroupId(IMediaRouterClient client, String groupId) {
    }
}
