package org.andruna.server;

import android.app.admin.DevicePolicyManager;
import android.app.admin.IDevicePolicyManager;
import android.content.ComponentName;
import android.os.Bundle;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.UserHandle;

import org.andruna.server.gen.UnsupportedIDevicePolicyManager;

import java.util.List;

/**
 * {@code device_policy}: a device with no device administrators, no device
 * or profile owner and no policies, which is what an unmanaged Android
 * device answers. Apps (launchers that lock the screen, apps that check
 * for a work profile or a camera policy) get the read answers; an app
 * cannot become an administrator (no settings screen activates one), so
 * {@code lockNow} is refused with Android's own SecurityException for a
 * caller that is not an active admin. App data is not encrypted per
 * directory (ADR 0092), so storage encryption is reported inactive.
 *
 * <p>Implemented: isAdminActive, getActiveAdmins, packageHasActiveAdmins,
 * getDeviceOwnerComponent, hasDeviceOwner, getDeviceOwnerName,
 * getDeviceOwnerOrganizationName, getProfileOwnerAsUser,
 * isOrganizationOwnedDeviceWithManagedProfile, isManagedProfile,
 * getPolicyManagedProfiles, isDeviceProvisioned, getPasswordQuality,
 * isActivePasswordSufficient, getStorageEncryptionStatus,
 * getCameraDisabled, getScreenCaptureDisabled, getKeyguardDisabledFeatures,
 * getNearbyNotificationStreamingPolicy, getUserRestrictions,
 * getPermittedAccessibilityServices, getPermittedInputMethods,
 * getLockTaskPackages, isLockTaskPermitted, lockNow. Other methods:
 * Android's unsupported path.
 */
public final class DevicePolicyManagerService extends UnsupportedIDevicePolicyManager {
    public static final String NAME = "device_policy";

    private final Coverage mCoverage;

    public DevicePolicyManagerService() {
        mCoverage = new Coverage(NAME, getClass(), IDevicePolicyManager.Stub.class);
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

    @Override
    public boolean isAdminActive(ComponentName policyReceiver, int userHandle) {
        return false;
    }

    @Override
    public List<ComponentName> getActiveAdmins(int userHandle) {
        // Android returns null when the user has no admins.
        return null;
    }

    @Override
    public boolean packageHasActiveAdmins(String packageName, int userHandle) {
        return false;
    }

    @Override
    public ComponentName getDeviceOwnerComponent(boolean callingUserOnly) {
        return null;
    }

    @Override
    public boolean hasDeviceOwner() {
        return false;
    }

    @Override
    public String getDeviceOwnerName() {
        return null;
    }

    @Override
    public CharSequence getDeviceOwnerOrganizationName() {
        return null;
    }

    @Override
    public ComponentName getProfileOwnerAsUser(int userHandle) {
        return null;
    }

    @Override
    public boolean isOrganizationOwnedDeviceWithManagedProfile() {
        return false;
    }

    @Override
    public boolean isManagedProfile(ComponentName admin) {
        return false;
    }

    @Override
    public List<UserHandle> getPolicyManagedProfiles(UserHandle userHandle) {
        return List.of();
    }

    @Override
    public boolean isDeviceProvisioned() {
        return true;
    }

    @Override
    public int getPasswordQuality(ComponentName who, int userHandle, boolean parent) {
        return DevicePolicyManager.PASSWORD_QUALITY_UNSPECIFIED;
    }

    @Override
    public boolean isActivePasswordSufficient(String callerPackageName, int userHandle,
            boolean parent) {
        // Only an admin may ask (Android throws for others).
        throw new SecurityException("No active admin owned by uid "
                + android.os.Binder.getCallingUid());
    }

    @Override
    public int getStorageEncryptionStatus(String callerPackage, int userHandle) {
        return DevicePolicyManager.ENCRYPTION_STATUS_INACTIVE;
    }

    @Override
    public boolean getCameraDisabled(ComponentName who, String callerPackageName,
            int userHandle, boolean parent) {
        return false;
    }

    @Override
    public boolean getScreenCaptureDisabled(ComponentName who, int userHandle, boolean parent) {
        return false;
    }

    @Override
    public int getKeyguardDisabledFeatures(ComponentName who, int userHandle, boolean parent) {
        return DevicePolicyManager.KEYGUARD_DISABLE_FEATURES_NONE;
    }

    @Override
    public int getNearbyNotificationStreamingPolicy(int userId) {
        return DevicePolicyManager.NEARBY_STREAMING_NOT_CONTROLLED_BY_POLICY;
    }

    @Override
    public Bundle getUserRestrictions(ComponentName who, String callerPackage, boolean parent) {
        return new Bundle();
    }

    @Override
    public List<String> getPermittedAccessibilityServices(ComponentName admin) {
        // null: every service is permitted.
        return null;
    }

    @Override
    public List<String> getPermittedInputMethods(ComponentName admin, String callerPackageName,
            boolean parent) {
        return null;
    }

    @Override
    public String[] getLockTaskPackages(ComponentName who, String callerPackageName) {
        return new String[0];
    }

    @Override
    public boolean isLockTaskPermitted(String pkg) {
        return false;
    }

    @Override
    public void lockNow(int flags, String callerPackageName, boolean parent) {
        // Android's answer to a caller that is not an active admin with
        // the force-lock policy.
        throw new SecurityException("No active admin owned by uid "
                + android.os.Binder.getCallingUid() + " for policy #3");
    }
}
