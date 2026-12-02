/*
 * Parts of the WebView API that WebView2 does not back yet (ADR 0116):
 * honest empty answers, never pretended success.
 */
package org.andruna.webkit;

import android.webkit.ServiceWorkerClient;
import android.webkit.ServiceWorkerController;
import android.webkit.ServiceWorkerWebSettings;
import android.webkit.TracingConfig;
import android.webkit.TracingController;
import android.webkit.WebSettings;
import android.webkit.WebViewDatabase;

import java.io.OutputStream;
import java.util.concurrent.Executor;

final class Unsupported {
    private Unsupported() {}

    /** No tracing: start is ignored and stop reports that none ran. */
    static final TracingController TRACING = new TracingController() {
        @Override
        public void start(TracingConfig tracingConfig) {}

        @Override
        public boolean stop(OutputStream outputStream, Executor executor) {
            return false;
        }

        @Override
        public boolean isTracing() {
            return false;
        }
    };

    /** Service workers run in WebView2 with its own defaults; the app's
     *  client is not called. */
    static final ServiceWorkerController SERVICE_WORKERS = new ServiceWorkerController() {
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

        @Override
        public ServiceWorkerWebSettings getServiceWorkerWebSettings() {
            return mSettings;
        }

        @Override
        public void setServiceWorkerClient(ServiceWorkerClient client) {}
    };

    /** WebView2 keeps form and password data itself; none is reported. */
    static final class Database extends WebViewDatabase {
        @Override
        public boolean hasUsernamePassword() {
            return false;
        }

        @Override
        public void clearUsernamePassword() {}

        @Override
        public boolean hasHttpAuthUsernamePassword() {
            return false;
        }

        @Override
        public void clearHttpAuthUsernamePassword() {}

        @Override
        public void setHttpAuthUsernamePassword(String host, String realm, String username,
                String password) {}

        @Override
        public String[] getHttpAuthUsernamePassword(String host, String realm) {
            return null;
        }

        @Override
        public boolean hasFormData() {
            return false;
        }

        @Override
        public void clearFormData() {}
    }
}
