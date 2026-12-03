// Andruna public site: the theme toggle and the copy buttons.
// The theme chosen before this file loads is set by a small inline script in
// each page's head, so the page does not flash in the wrong theme.
(function () {
  "use strict";

  var KEY = "andruna-theme";
  var root = document.documentElement;
  var dark = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;

  function current() {
    var chosen = root.getAttribute("data-theme");
    if (chosen === "light" || chosen === "dark") {
      return chosen;
    }
    return dark && dark.matches ? "dark" : "light";
  }

  var toggle = document.getElementById("theme-toggle");

  function sync() {
    if (toggle) {
      toggle.setAttribute("aria-pressed", current() === "dark" ? "true" : "false");
    }
  }

  if (toggle) {
    toggle.addEventListener("click", function () {
      var next = current() === "dark" ? "light" : "dark";
      root.setAttribute("data-theme", next);
      try {
        localStorage.setItem(KEY, next);
      } catch (e) {
        // Storage may be blocked; the choice then lasts for this page only.
      }
      sync();
    });
    if (dark && dark.addEventListener) {
      dark.addEventListener("change", sync);
    }
    sync();
  }

  // Copy buttons: <button class="copy" data-copy="element-id"
  // aria-label="Copy" data-copied="Copied" hidden>. They hold two icons; the
  // "copied" class shows the check mark for two seconds.
  if (navigator.clipboard && window.isSecureContext) {
    var buttons = document.querySelectorAll("button.copy[data-copy]");
    Array.prototype.forEach.call(buttons, function (button) {
      var label = button.getAttribute("aria-label");
      button.hidden = false;
      button.addEventListener("click", function () {
        var source = document.getElementById(button.getAttribute("data-copy"));
        if (!source) {
          return;
        }
        navigator.clipboard.writeText(source.textContent.trim()).then(function () {
          button.classList.add("copied");
          button.setAttribute("aria-label", button.getAttribute("data-copied") || label);
          window.setTimeout(function () {
            button.classList.remove("copied");
            button.setAttribute("aria-label", label);
          }, 2000);
        });
      });
    });
  }
})();
