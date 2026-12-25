// The light and dark modes: the device's, until the visitor chooses one. The browser keeps the choice
// in its local storage, so the server neither knows it nor sets a cookie.
(function () {
  "use strict";
  const root = document.documentElement;
  const device = window.matchMedia("(prefers-color-scheme: dark)");

  // A browser may refuse to keep anything; then a choice lasts as long as the page.
  function kept() {
    try {
      return localStorage.getItem("mode");
    } catch (_) {
      return null;
    }
  }
  function keep(mode) {
    try {
      localStorage.setItem("mode", mode);
    } catch (_) {}
  }

  const choice = kept();
  if (choice === "light" || choice === "dark") root.dataset.mode = choice;

  function dark() {
    return root.dataset.mode ? root.dataset.mode === "dark" : device.matches;
  }

  // Some browsers do not let the keyboard reach a table that scrolls.
  document.addEventListener("DOMContentLoaded", function () {
    for (const table of document.querySelectorAll("table")) {
      if (table.scrollWidth > table.clientWidth) table.tabIndex = 0;
    }
  });

  // The button works only with this script, so only this script shows it.
  document.addEventListener("DOMContentLoaded", function () {
    const button = document.getElementById("mode");
    if (!button) return;
    function show() {
      button.setAttribute("aria-pressed", String(dark()));
    }
    button.addEventListener("click", function () {
      root.dataset.mode = dark() ? "light" : "dark";
      keep(root.dataset.mode);
      show();
    });
    device.addEventListener("change", show);
    button.hidden = false;
    show();
  });
})();
