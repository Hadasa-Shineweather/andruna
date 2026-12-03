package org.andruna.server;

import android.Manifest;
import android.content.pm.PackageManager;
import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;
import android.telephony.TelephonyCallback;

import com.android.internal.telephony.ICarrierConfigChangeListener;
import com.android.internal.telephony.ICarrierPrivilegesCallback;
import com.android.internal.telephony.IOnSubscriptionsChangedListener;
import com.android.internal.telephony.IPhoneStateListener;
import com.android.internal.telephony.ISatelliteStateChangeListener;
import com.android.internal.telephony.ITelephonyRegistry;

import org.andruna.server.gen.UnsupportedITelephonyRegistry;

/**
 * {@code telephony.registry} (ADR 0147): the telephony state listeners of
 * a device without telephony. TelephonyManager's
 * {@code registerTelephonyCallback} and {@code listen},
 * SubscriptionManager's subscription listeners and CarrierConfigManager's
 * change listeners register here, and are accepted.
 *
 * <p>Nothing is ever delivered, as on an Android device without
 * telephony: Android's TelephonyRegistry sends the initial states of a
 * registration ({@code notifyNow}) only for a valid phone id, and the
 * device has no modem ({@code TelephonyManager.getActiveModemCount()} is
 * 0 when the device is neither voice, SMS nor data capable, ADR 0139);
 * no phone process notifies a state change, and no subscription or
 * carrier configuration ever changes.
 *
 * <p>The permission checks of Android's {@code listen} that throw are
 * kept: the precise phone state events need READ_PRECISE_PHONE_STATE (or
 * carrier privileges, which no app has here), the emergency events
 * READ_ACTIVE_EMERGENCY_SESSION, the privileged events
 * READ_PRIVILEGED_PHONE_STATE and the emergency mode event
 * READ_BASIC_PHONE_STATE. The checks that only skip the registration
 * (READ_PHONE_STATE, location) change nothing when nothing is delivered.
 *
 * <p>The {@code notify*} methods are the phone process's; they take
 * Android's unsupported path.
 */
public final class TelephonyRegistryService extends UnsupportedITelephonyRegistry {
    public static final String NAME = "telephony.registry";

    private static final int[] PRECISE = {
        TelephonyCallback.EVENT_PRECISE_DATA_CONNECTION_STATE_CHANGED,
        TelephonyCallback.EVENT_DATA_CONNECTION_REAL_TIME_INFO_CHANGED,
        TelephonyCallback.EVENT_PRECISE_CALL_STATE_CHANGED,
        TelephonyCallback.EVENT_CALL_DISCONNECT_CAUSE_CHANGED,
        TelephonyCallback.EVENT_CALL_ATTRIBUTES_CHANGED,
        TelephonyCallback.EVENT_IMS_CALL_DISCONNECT_CAUSE_CHANGED,
        TelephonyCallback.EVENT_REGISTRATION_FAILURE,
        TelephonyCallback.EVENT_BARRING_INFO_CHANGED,
        TelephonyCallback.EVENT_PHYSICAL_CHANNEL_CONFIG_CHANGED,
        TelephonyCallback.EVENT_DATA_ENABLED_CHANGED,
        TelephonyCallback.EVENT_LINK_CAPACITY_ESTIMATE_CHANGED,
        TelephonyCallback.EVENT_MEDIA_QUALITY_STATUS_CHANGED,
    };
    private static final int[] EMERGENCY = {
        TelephonyCallback.EVENT_OUTGOING_EMERGENCY_CALL,
        TelephonyCallback.EVENT_OUTGOING_EMERGENCY_SMS,
    };
    private static final int[] PRIVILEGED = {
        TelephonyCallback.EVENT_SRVCC_STATE_CHANGED,
        TelephonyCallback.EVENT_VOICE_ACTIVATION_STATE_CHANGED,
        TelephonyCallback.EVENT_RADIO_POWER_STATE_CHANGED,
        TelephonyCallback.EVENT_ALLOWED_NETWORK_TYPE_LIST_CHANGED,
        TelephonyCallback.EVENT_EMERGENCY_CALLBACK_MODE_CHANGED,
        TelephonyCallback.EVENT_SIMULTANEOUS_CELLULAR_CALLING_SUBSCRIPTIONS_CHANGED,
        TelephonyCallback.EVENT_CELLULAR_IDENTIFIER_DISCLOSED_CHANGED,
        TelephonyCallback.EVENT_SECURITY_ALGORITHMS_CHANGED,
        TelephonyCallback.EVENT_NETWORK_SECURITY_EVENTS,
    };
    private static final int[] BASIC = {
        TelephonyCallback.EVENT_DOMAIN_SELECTION_EMERGENCY_MODE_CHANGED,
    };

    private final Control mControl;
    private final Coverage mCoverage;

    public TelephonyRegistryService(Control control) {
        mControl = control;
        mCoverage = new Coverage(NAME, getClass(), ITelephonyRegistry.Stub.class);
    }

    @Override
    public boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (mCoverage.unsupported(code)) {
            return false;
        }
        return super.onTransact(code, data, reply, flags);
    }

    private static boolean any(int[] events, int[] set) {
        for (int e : events) {
            for (int s : set) {
                if (e == s) {
                    return true;
                }
            }
        }
        return false;
    }

    private static void enforce(int uid, String permission, String message) {
        if (Permissions.check(permission, uid) != PackageManager.PERMISSION_GRANTED) {
            throw new SecurityException(message + ": uid " + uid + " lacks " + permission);
        }
    }

    @Override
    public void listenWithEventList(boolean renounceFineLocationAccess,
            boolean renounceCoarseLocationAccess, int subId, String pkg, String featureId,
            IPhoneStateListener callback, int[] events, boolean notifyNow) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, pkg);
        if (events == null || events.length == 0) {
            // Unregistration.
            return;
        }
        if (any(events, PRECISE)) {
            // Android falls back to carrier privileges, which no app has.
            enforce(uid, Manifest.permission.READ_PRECISE_PHONE_STATE, "listen");
        }
        if (any(events, EMERGENCY)) {
            enforce(uid, Manifest.permission.READ_ACTIVE_EMERGENCY_SESSION, "listen");
        }
        if (any(events, PRIVILEGED)) {
            enforce(uid, Manifest.permission.READ_PRIVILEGED_PHONE_STATE, "listen");
        }
        if (any(events, BASIC)) {
            enforce(uid, Manifest.permission.READ_BASIC_PHONE_STATE, "listen");
        }
        // Accepted; no phone id is valid, so nothing is sent now or later.
    }

    @Override
    public void addOnSubscriptionsChangedListener(String pkg, String featureId,
            IOnSubscriptionsChangedListener callback) {
        Callers.checkPackage(mControl, Binder.getCallingUid(), pkg);
    }

    @Override
    public void addOnOpportunisticSubscriptionsChangedListener(String pkg, String featureId,
            IOnSubscriptionsChangedListener callback) {
        Callers.checkPackage(mControl, Binder.getCallingUid(), pkg);
    }

    @Override
    public void removeOnSubscriptionsChangedListener(String pkg,
            IOnSubscriptionsChangedListener callback) {
    }

    @Override
    public void addCarrierPrivilegesCallback(int phoneId, ICarrierPrivilegesCallback callback,
            String pkg, String featureId) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, pkg);
        enforce(uid, Manifest.permission.READ_PRIVILEGED_PHONE_STATE,
                "addCarrierPrivilegesCallback");
    }

    @Override
    public void removeCarrierPrivilegesCallback(ICarrierPrivilegesCallback callback,
            String pkg) {
    }

    @Override
    public void addCarrierConfigChangeListener(ICarrierConfigChangeListener listener,
            String pkg, String featureId) {
        Callers.checkPackage(mControl, Binder.getCallingUid(), pkg);
    }

    @Override
    public void removeCarrierConfigChangeListener(ICarrierConfigChangeListener listener,
            String pkg) {
    }

    @Override
    public void addSatelliteStateChangeListener(ISatelliteStateChangeListener listener,
            String pkg, String featureId) {
        int uid = Binder.getCallingUid();
        Callers.checkPackage(mControl, uid, pkg);
        // Android: READ_PHONE_STATE on an active subscription (there is
        // none) or READ_BASIC_PHONE_STATE.
        enforce(uid, Manifest.permission.READ_BASIC_PHONE_STATE,
                "addSatelliteStateChangeListener");
    }

    @Override
    public void removeSatelliteStateChangeListener(ISatelliteStateChangeListener listener,
            String pkg) {
    }
}
