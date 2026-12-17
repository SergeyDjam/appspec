/* appspec storefront search: client-side filter, vanilla JS, no frameworks. */
(() => {
  "use strict";

  const input = document.getElementById("search");
  if (!input) return;
  const grid = document.getElementById("all-packages");
  if (!grid) return;

  const cards = () => Array.from(grid.querySelectorAll("[data-package]"));
  const count = document.getElementById("search-count");
  const empty = document.getElementById("search-empty");
  const source = input.getAttribute("data-src") || "data/search.json";

  const apply = (query) => {
    const q = query.trim().toLowerCase();
    let visible = 0;
    for (const card of cards()) {
      const hay = card.dataset.search || "";
      const hit = !q || hay.indexOf(q) !== -1;
      card.hidden = !hit;
      if (hit) visible += 1;
    }
    if (count) count.textContent = q ? String(visible) : "";
    if (empty) empty.hidden = !(q && visible === 0);
  };

  const initial = new URLSearchParams(window.location.search).get("q") || "";
  if (initial) input.value = initial;

  fetch(source, { cache: "no-store" })
    .then((res) => (res.ok ? res.json() : []))
    .then((list) => {
      const byName = new Map();
      for (const pkg of list) byName.set(pkg.name, pkg);
      for (const card of cards()) {
        const pkg = byName.get(card.dataset.package);
        if (!pkg) continue;
        card.dataset.search = [
          pkg.name,
          pkg.display_name || "",
          pkg.summary || "",
          (pkg.categories || []).join(" "),
          (pkg.tags || []).join(" "),
        ]
          .join(" ")
          .toLowerCase();
      }
    })
    .catch(() => undefined)
    .finally(() => apply(initial));

  input.addEventListener("input", () => apply(input.value));
  new MutationObserver(() => apply(input.value)).observe(grid, { childList: true });
})();
