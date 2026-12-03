// A service worker of https://localhost: its own request goes to the app's
// ServiceWorkerClient.
self.addEventListener("install", function (e) {
  e.waitUntil(fetch("/sw-probe").then(function (r) { return r.text(); }));
  self.skipWaiting();
});
