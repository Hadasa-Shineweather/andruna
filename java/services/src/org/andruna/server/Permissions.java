package org.andruna.server;

import android.content.AttributionSource;
import android.content.pm.PackageManager;
import android.os.PermissionEnforcer;
import android.os.Process;

import java.util.List;

/**
 * Permission state: system uids (below {@code FIRST_APPLICATION_UID}) hold
 * every permission; an app holds the permissions sysd reports as granted
 * for its package (andruna-pkg's install record). Nothing is granted that
 * sysd did not report (docs/spec/06-compatibility-policy.md, rule 4).
 */
public final class Permissions {
    private static Control sControl;

    private Permissions() {}

    static synchronized void init(Control control) {
        sControl = control;
    }

    /** {@link PackageManager#PERMISSION_GRANTED} or {@code PERMISSION_DENIED}. */
    public static int check(String permission, int uid) {
        if (permission == null) {
            return PackageManager.PERMISSION_DENIED;
        }
        if (Process.isCoreUid(uid) || uid < Process.FIRST_APPLICATION_UID) {
            return PackageManager.PERMISSION_GRANTED;
        }
        Control c;
        synchronized (Permissions.class) {
            c = sControl;
        }
        if (c == null) {
            return PackageManager.PERMISSION_DENIED;
        }
        List<Control.Pkg> pkgs = c.packagesForUid(uid);
        for (Control.Pkg p : pkgs) {
            if (p.granted.contains(permission)) {
                return PackageManager.PERMISSION_GRANTED;
            }
        }
        return PackageManager.PERMISSION_DENIED;
    }

    /**
     * Whether the user allowed the app op {@code op} (a special app
     * access, ADR 0146) for {@code packageName}, or for a package of
     * {@code uid} when the package is not named.
     */
    public static boolean opAllowed(String op, int uid, String packageName) {
        Control c;
        synchronized (Permissions.class) {
            c = sControl;
        }
        if (c == null || op == null) {
            return false;
        }
        if (packageName != null) {
            Control.Pkg p = c.pkg(packageName);
            return p != null && p.uid == uid && p.ops.contains(op);
        }
        for (Control.Pkg p : c.packagesForUid(uid)) {
            if (p.ops.contains(op)) {
                return true;
            }
        }
        return false;
    }

    /** Whether sysd reports {@code permission} as denied once for the package. */
    public static boolean rationale(String packageName, String permission) {
        Control c;
        synchronized (Permissions.class) {
            c = sControl;
        }
        if (c == null || packageName == null) {
            return false;
        }
        Control.Pkg p = c.pkg(packageName);
        return p != null && p.rationale.contains(permission);
    }

    /** The enforcer of the services' {@code @EnforcePermission} methods. */
    public static final class Enforcer extends PermissionEnforcer {
        public static final Enforcer INSTANCE = new Enforcer();

        private Enforcer() {
            super();
        }

        @Override
        protected int checkPermission(String permission, AttributionSource source) {
            return check(permission, source.getUid());
        }

        @Override
        protected int checkPermission(String permission, int pid, int uid) {
            return check(permission, uid);
        }
    }
}
