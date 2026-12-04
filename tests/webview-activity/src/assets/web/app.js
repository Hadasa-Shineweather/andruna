// Served by the app's shouldInterceptRequest at https://localhost/app.js:
// fetches and an XHR the app answers, the origin's cookies, storage and a
// service worker. The results go to the activity as one JSON report.
document.getElementById("h").textContent = "served";
(async function () {
  var r = {};
  try {
    r.h = document.getElementById("h").textContent;
    r.bg = getComputedStyle(document.body).backgroundColor;
    r.secure = window.isSecureContext;
    r.origin = location.origin;
    var f = await fetch("/api/data");
    r.fetch = f.status + " " + f.statusText + " " + f.headers.get("X-Andruna") + " "
        + f.headers.get("Content-Type") + " " + (await f.json()).n;
    r.xhr = await new Promise(function (ok) {
      var x = new XMLHttpRequest();
      x.open("GET", "/missing");
      x.onloadend = function () { ok(x.status + " " + x.responseText); };
      x.send();
    });
    var p = await fetch("/api/echo", { method: "POST", headers: { "X-Req": "r1" }, body: "payload" });
    r.post = p.status + " " + (await p.text());
    var b = new Uint8Array(await (await fetch("/big.bin")).arrayBuffer());
    r.big = b.length + " " + b[0] + " " + b[b.length - 1];
    document.cookie = "k=v1; Secure; SameSite=Strict";
    r.cookie = document.cookie;
    localStorage.setItem("ls", "v2");
    r.storage = localStorage.getItem("ls");
    var reg = await navigator.serviceWorker.register("/sw.js");
    await navigator.serviceWorker.ready;
    r.sw = reg.scope;
  } catch (e) {
    r.error = String(e);
  }
  Android.done("local " + JSON.stringify(r));
})();
