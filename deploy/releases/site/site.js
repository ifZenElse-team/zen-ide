(function () {
  "use strict";
  var KEY = "zen-theme";
  var ORDER = ["system", "light", "dark"];
  var NAMES = { system: "System", light: "Light", dark: "Dark" };
  var COLORS = { light: "#FBFBFC", dark: "#161719" };
  var root = document.documentElement;
  var toggle = document.querySelector("[data-theme-toggle]");
  if (!toggle) return;
  var metas = Array.prototype.slice.call(document.querySelectorAll('meta[name="theme-color"]'));
  var original = metas.map(function (meta) { return meta.getAttribute("content"); });

  function stored() {
    try {
      var value = window.localStorage.getItem(KEY);
      return value === "light" || value === "dark" ? value : "system";
    } catch (e) {
      return "system";
    }
  }
  function remember(choice) {
    try {
      if (choice === "system") window.localStorage.removeItem(KEY);
      else window.localStorage.setItem(KEY, choice);
    } catch (e) {}
  }
  function next(choice) {
    return ORDER[(ORDER.indexOf(choice) + 1) % ORDER.length];
  }
  function apply(choice) {
    if (choice === "light" || choice === "dark") root.setAttribute("data-theme", choice);
    else root.removeAttribute("data-theme");
    metas.forEach(function (meta, i) { meta.setAttribute("content", COLORS[choice] || original[i]); });
    var label = "Theme: " + NAMES[choice] + ". Switch to " + NAMES[next(choice)];
    toggle.setAttribute("data-choice", choice);
    toggle.setAttribute("aria-label", label);
    toggle.setAttribute("title", label);
  }
  toggle.addEventListener("click", function () {
    var choice = next(toggle.getAttribute("data-choice") || "system");
    remember(choice);
    apply(choice);
  });
  apply(stored());
})();
