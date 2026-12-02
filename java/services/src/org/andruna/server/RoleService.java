package org.andruna.server;

import android.os.Binder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.UserHandle;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * {@code role} (ADR 0138, the maintainer's decision: no role holders).
 * Android's roles (home, browser, dialer, SMS, assistant...) are held by
 * apps the user picks in the permission controller; Andruna has none, and
 * Windows keeps its own defaults. So no role is available, none is held,
 * there are no holders and no default applications; holder listeners are
 * accepted and never called. An app that asks for a role
 * ({@code createRequestRoleIntent}) finds it unavailable first, as on a
 * device whose permission controller offers it no such role.
 *
 * <p>A plain Binder that reads the parcels of the generated proxy, like
 * {@link TrustService}: IRoleManager comes from the Permission module,
 * compiled into framework.jar when referenced (aosp/framework/sources.toml);
 * its transaction codes are read from its Stub at run time. Other methods:
 * Android's unsupported path.
 */
public final class RoleService extends Binder {
    public static final String NAME = "role";
    static final String DESCRIPTOR = "android.app.role.IRoleManager";

    private final Map<Integer, String> mNames = new HashMap<>();

    public RoleService() {
        attachInterface(null, DESCRIPTOR);
        try {
            Class<?> stub = Class.forName(DESCRIPTOR + "$Stub");
            for (Field f : stub.getDeclaredFields()) {
                if (f.getName().startsWith("TRANSACTION_") && f.getType() == int.class
                        && Modifier.isStatic(f.getModifiers())) {
                    f.setAccessible(true);
                    mNames.put(f.getInt(null), f.getName().substring("TRANSACTION_".length()));
                }
            }
        } catch (ReflectiveOperationException e) {
            // The framework has no RoleManager: no call can come.
        }
    }

    @Override
    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
            throws RemoteException {
        if (code < FIRST_CALL_TRANSACTION || code > LAST_CALL_TRANSACTION) {
            return super.onTransact(code, data, reply, flags);
        }
        String name = mNames.get(code);
        if (name == null) {
            Missing.count(Binder.getCallingUid(), NAME + ".transaction" + code);
            return false;
        }
        data.enforceInterface(DESCRIPTOR);
        switch (name) {
            case "isRoleAvailableAsUser":
            case "isRoleVisibleAsUser":
            case "isRoleFallbackEnabledAsUser":
                data.readString();
                data.readInt();
                reply.writeNoException();
                reply.writeBoolean(false);
                return true;
            case "isRoleHeldAsUser":
            case "isApplicationVisibleForRoleAsUser":
                data.readString();
                data.readString();
                data.readInt();
                reply.writeNoException();
                reply.writeBoolean(false);
                return true;
            case "getRoleHoldersAsUser":
                data.readString();
                data.readInt();
                reply.writeNoException();
                reply.writeStringList(List.of());
                return true;
            case "getDefaultApplicationAsUser":
                data.readString();
                data.readInt();
                reply.writeNoException();
                reply.writeString(null);
                return true;
            case "getActiveUserForRoleAsUser":
                data.readString();
                data.readInt();
                reply.writeNoException();
                reply.writeInt(UserHandle.USER_NULL);
                return true;
            case "getBrowserRoleHolder":
            case "getSmsRoleHolder":
            case "getEmergencyRoleHolder":
                data.readInt();
                reply.writeNoException();
                reply.writeString(null);
                return true;
            case "isBypassingRoleQualification":
                reply.writeNoException();
                reply.writeBoolean(false);
                return true;
            case "addOnRoleHoldersChangedListenerAsUser":
            case "removeOnRoleHoldersChangedListenerAsUser":
                data.readStrongBinder();
                data.readInt();
                reply.writeNoException();
                return true;
            default:
                Missing.count(Binder.getCallingUid(), NAME + "." + name);
                return false;
        }
    }
}
