package org.andruna.server;

import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.os.Parcel;
import android.os.RemoteException;
import android.webkit.IWebViewUpdateService;
import android.webkit.WebViewFactory;
import android.webkit.WebViewProviderInfo;
import android.webkit.WebViewProviderResponse;

import org.andruna.server.gen.UnsupportedIWebViewUpdateService;

/**
 * {@code webviewupdate} (docs/decisions/0144): the system's one WebView
 * provider, {@link WebViewPackage}. WebViewFactory asks it which package
 * provides WebView ({@code waitForAndGetProvider}), and
 * {@code WebView.getCurrentWebViewPackage} reads the current package from
 * it before a WebView is loaded. Without a WebView2 runtime there is no
 * valid provider: the current package is null and waitForAndGetProvider
 * answers {@code LIBLOAD_FAILED_LISTING_WEBVIEW_PACKAGES}, as Android's
 * service does when no provider package is installed.
 *
 * <p>Not implemented (Android's unsupported path, {@link Coverage}):
 * changing the provider (there is one) and the relro notification (no
 * relro process).
 */
public final class WebViewUpdateService extends UnsupportedIWebViewUpdateService {
    public static final String NAME = "webviewupdate";
    /** What Android's service reads the provider package with. */
    private static final int PACKAGE_FLAGS =
            PackageManager.GET_META_DATA | PackageManager.GET_SIGNATURES;

    private final Coverage mCoverage;

    public WebViewUpdateService() {
        mCoverage = new Coverage(NAME, getClass(), IWebViewUpdateService.Stub.class);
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

    private static PackageInfo current() {
        String v = WebViewPackage.version();
        return v == null ? null : WebViewPackage.packageInfo(v, PACKAGE_FLAGS);
    }

    private static WebViewProviderInfo info() {
        return new WebViewProviderInfo(WebViewPackage.NAME, WebViewPackage.LABEL, true, false,
                null);
    }

    @Override
    public WebViewProviderResponse waitForAndGetProvider() {
        PackageInfo pi = current();
        return new WebViewProviderResponse(pi, pi != null ? WebViewFactory.LIBLOAD_SUCCESS
                : WebViewFactory.LIBLOAD_FAILED_LISTING_WEBVIEW_PACKAGES);
    }

    @Override
    public PackageInfo getCurrentWebViewPackage() {
        return current();
    }

    @Override
    public String getCurrentWebViewPackageName() {
        return WebViewPackage.installed() ? WebViewPackage.NAME : null;
    }

    @Override
    public WebViewProviderInfo[] getValidWebViewPackages() {
        return WebViewPackage.installed() ? new WebViewProviderInfo[] {info()}
                : new WebViewProviderInfo[0];
    }

    @Override
    public WebViewProviderInfo[] getAllWebViewPackages() {
        return new WebViewProviderInfo[] {info()};
    }

    @Override
    public WebViewProviderInfo getDefaultWebViewPackage() {
        return info();
    }
}
