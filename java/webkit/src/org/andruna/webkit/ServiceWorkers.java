/*
 * ServiceWorkerController (ADR 0116): the app's ServiceWorkerClient is
 * offered the requests of service and shared workers.
 */
package org.andruna.webkit;

import android.webkit.ServiceWorkerClient;
import android.webkit.ServiceWorkerController;
import android.webkit.ServiceWorkerWebSettings;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;

/**
 * Workers run in WebView2. Their requests reach the host like a page's
 * (WebView2's request source kinds); a request a worker made goes to the
 * client set here, as Android sends it to ServiceWorkerClient rather than
 * to a WebViewClient. The settings are kept but not applied: WebView2 runs
 * workers with its own cache and network settings.
 */
final class ServiceWorkers extends ServiceWorkerController {
    static final ServiceWorkers INSTANCE = new ServiceWorkers();

    private volatile ServiceWorkerClient mClient;

    private final ServiceWorkerWebSettings mSettings = new ServiceWorkerWebSettings() {
        private int mCacheMode = WebSettings.LOAD_DEFAULT;
        private boolean mContent = true;
        private boolean mFile;
        private boolean mBlock;

        @Override
        public void setCacheMode(int mode) {
            mCacheMode = mode;
        }

        @Override
        public int getCacheMode() {
            return mCacheMode;
        }

        @Override
        public void setAllowContentAccess(boolean allow) {
            mContent = allow;
        }

        @Override
        public boolean getAllowContentAccess() {
            return mContent;
        }

        @Override
        public void setAllowFileAccess(boolean allow) {
            mFile = allow;
        }

        @Override
        public boolean getAllowFileAccess() {
            return mFile;
        }

        @Override
        public void setBlockNetworkLoads(boolean flag) {
            mBlock = flag;
        }

        @Override
        public boolean getBlockNetworkLoads() {
            return mBlock;
        }
    };

    private ServiceWorkers() {}

    @Override
    public ServiceWorkerWebSettings getServiceWorkerWebSettings() {
        return mSettings;
    }

    @Override
    public void setServiceWorkerClient(ServiceWorkerClient client) {
        mClient = client;
        HostBridge.interceptChanged();
    }

    /** Whether the app's client looks at workers' requests. */
    static boolean intercepts() {
        ServiceWorkerClient c = INSTANCE.mClient;
        return c != null && WebViewImpl.overrides(c.getClass(), ServiceWorkerClient.class,
                "shouldInterceptRequest");
    }

    /** The app's response to a worker's request, or null. */
    static WebResourceResponse intercept(WebResourceRequest request) {
        ServiceWorkerClient c = INSTANCE.mClient;
        return c == null ? null : c.shouldInterceptRequest(request);
    }
}
