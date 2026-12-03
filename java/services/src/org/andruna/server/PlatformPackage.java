package org.andruna.server;

import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.content.pm.SigningDetails;
import android.content.pm.SigningInfo;
import android.os.Build;
import android.os.Process;
import android.util.Base64;

/**
 * The platform package, {@code android} (ADR 0128): what the package
 * manager answers for it, as Android's does from framework-res.apk. The
 * legacy PackageParser the system server uses cannot parse this
 * framework-res.apk (its permissions use protection levels it does not
 * know), so the package is described here: uid 1000, a persistent system
 * app of the running SDK, and one signing certificate.
 *
 * <p>Every Android device's platform is signed with its maker's own
 * platform key; Andruna's is a self-signed certificate made for this
 * purpose ({@code CN=Andruna platform}, P-256), of which only the public
 * certificate exists: nothing is signed with it, apps only compare it (a
 * media app accepts callers signed like the platform as system callers).
 */
final class PlatformPackage {
    private PlatformPackage() {}

    /** The DER certificate, base64. */
    static final String CERT =
            "MIIBczCCARmgAwIBAgIIGpy1OP4dFbQwCgYIKoZIzj0EAwIwLTEQMA4GA1UEChMHQW5kcnVuYTEZ"
            + "MBcGA1UEAxMQQW5kcnVuYSBwbGF0Zm9ybTAgFw0yNjEyMDIwNTA3NDZaGA8yMTI2MTEwODA1MDc0"
            + "NlowLTEQMA4GA1UEChMHQW5kcnVuYTEZMBcGA1UEAxMQQW5kcnVuYSBwbGF0Zm9ybTBZMBMGByqG"
            + "SM49AgEGCCqGSM49AwEHA0IABJCg2GTeSNUzVPIChvN5Ux0itNsUCOTugXiRKnWifvhHqAyX0bgJ"
            + "+DGpDU9XEiwQluaYAxLvDzlBLGUGcamToR6jITAfMB0GA1UdDgQWBBQ0rMvjSijxWVheQl8CBPWY"
            + "sF2Y8TAKBggqhkjOPQQDAgNIADBFAiAKBrpdviEqpiNBaJWb0xNgmSeToicmPvcZMljlel1k+gIh"
            + "AJ9B+WPyFAmX3GPyL5pKPIkKxBHC2IdCAY5LLiyHluV8";

    static Signature signature() {
        return new Signature(Base64.decode(CERT, Base64.DEFAULT));
    }

    static ApplicationInfo applicationInfo() {
        ApplicationInfo ai = new ApplicationInfo();
        ai.packageName = Packages.FRAMEWORK;
        ai.processName = "system";
        ai.uid = Process.SYSTEM_UID;
        ai.flags = ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_PERSISTENT
                | ApplicationInfo.FLAG_HAS_CODE | ApplicationInfo.FLAG_INSTALLED;
        ai.targetSdkVersion = Build.VERSION.SDK_INT;
        ai.minSdkVersion = Build.VERSION.SDK_INT;
        ai.enabled = true;
        ai.sourceDir = Packages.FRAMEWORK_RES;
        ai.publicSourceDir = Packages.FRAMEWORK_RES;
        ai.dataDir = "/data/system";
        ai.credentialProtectedDataDir = "/data/system";
        ai.deviceProtectedDataDir = "/data/system";
        return ai;
    }

    static PackageInfo packageInfo(int flags) {
        PackageInfo pi = new PackageInfo();
        pi.packageName = Packages.FRAMEWORK;
        pi.versionName = Build.VERSION.RELEASE;
        pi.setLongVersionCode(Build.VERSION.SDK_INT);
        pi.applicationInfo = applicationInfo();
        pi.firstInstallTime = 0;
        pi.lastUpdateTime = 0;
        sign(pi, flags);
        return pi;
    }

    /**
     * The platform's signature in {@code pi}, as {@code flags} ask for it
     * (also the system's built-in WebView provider's, {@link WebViewPackage}).
     */
    static void sign(PackageInfo pi, int flags) {
        Signature sig = signature();
        if ((flags & PackageManager.GET_SIGNATURES) != 0) {
            pi.signatures = new Signature[] {sig};
        }
        if ((flags & PackageManager.GET_SIGNING_CERTIFICATES) != 0) {
            pi.signingInfo = new SigningInfo(new SigningDetails(new Signature[] {sig},
                    SigningDetails.SignatureSchemeVersion.SIGNING_BLOCK_V3, null, null));
        }
    }
}
