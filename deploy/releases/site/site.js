(function () {
  "use strict";
  var KEY = "zen-theme";
  var root = document.documentElement;
  var group = document.querySelector(".theme-switch");
  if (!group) return;
  var buttons = Array.prototype.slice.call(group.querySelectorAll("button[data-theme-choice]"));
  var metas = Array.prototype.slice.call(document.querySelectorAll('meta[name="theme-color"]'));
  var original = metas.map(function (meta) { return meta.getAttribute("content"); });
  var colors = { light: "#FBFBFC", dark: "#161719" };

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
  function apply(choice) {
    if (choice === "light" || choice === "dark") root.setAttribute("data-theme", choice);
    else root.removeAttribute("data-theme");
    metas.forEach(function (meta, i) {
      meta.setAttribute("content", colors[choice] || original[i]);
    });
    buttons.forEach(function (button) {
      button.setAttribute("aria-pressed", String(button.getAttribute("data-theme-choice") === choice));
    });
  }
  buttons.forEach(function (button) {
    button.addEventListener("click", function () {
      var choice = button.getAttribute("data-theme-choice");
      remember(choice);
      apply(choice);
    });
  });
  apply(stored());
})();
