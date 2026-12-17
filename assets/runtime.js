/* appspec storefront runtime: fetch metadata, reconcile cards, self-update.
 * Vanilla JS, no frameworks. Untrusted values are written with textContent.
 */
(() => {
  "use strict";

  const body = document.body;
  const ds = body.dataset;
  if (!ds.runtimeRefresh) return;

  const kind = ds.runtimeKind || "local";
  const sources = (ds.runtimeSources || "")
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  const source = ds.runtimeSource || sources[0] || "";
  const catalogHref = ds.runtimeCatalog || "data/catalog.json";
  const linkPrefix = ds.runtimeLinkPrefix || "";
  const placeholder = ds.runtimePlaceholder || "";
  const refreshMs = Math.max(60000, parseInt(ds.runtimeRefresh, 10) || 3600000);
  let lastUpdated = ds.runtimeUpdated || "";
  let timer = 0;
  let busy = false;
  let loaded = false;
  let etag = "";
  let failures = 0;

  const statusEl = document.getElementById("runtime-status");
  const refreshBtn = document.getElementById("runtime-refresh");
  const banner = document.getElementById("runtime-banner");
  const grids = Array.from(document.querySelectorAll("[data-runtime-grid]"));
  const tpl = document.getElementById("card-template");
  const page = document.querySelector("[data-package-page]");
  const label = {
    updated: (statusEl && statusEl.dataset.i18nUpdated) || "Updated",
    checking: (statusEl && statusEl.dataset.i18nChecking) || "Checking for updates",
    offline: (statusEl && statusEl.dataset.i18nOffline) || "Source unavailable",
  };

  const now = () => new Date().toLocaleTimeString();
  const setStatus = (s) => {
    if (statusEl) statusEl.textContent = s;
  };
  const setField = (root, field, value) => {
    const el = root.querySelector('[data-field="' + field + '"]');
    if (el) el.textContent = value;
  };
  const safeHttp = (u) =>
    typeof u === "string" && /^https?:\/\/[^\s"'<>]+$/i.test(u) ? u : "";
  const safeCid = (c) =>
    typeof c === "string" && /^[A-Za-z0-9._-]+$/.test(c) ? c : "";
  const size = (n) => {
    if (!n) return "";
    if (n < 1024) return n + " B";
    if (n < 1024 * 1024) return (n / 1024).toFixed(1) + " KiB";
    return (n / (1024 * 1024)).toFixed(1) + " MiB";
  };

  function bases() {
    if (kind === "local" || !sources.length) return source ? [source] : [];
    return sources;
  }

  function endpoint() {
    if (kind === "local" || !source) return catalogHref;
    return source.replace(/\/+$/, "") + "/index.json";
  }

  function cmpVersion(a, b) {
    const av = String(a.version || "").split(".").map((n) => parseInt(n, 10) || 0);
    const bv = String(b.version || "").split(".").map((n) => parseInt(n, 10) || 0);
    for (let i = 0; i < Math.max(av.length, bv.length); i++) {
      const d = (av[i] || 0) - (bv[i] || 0);
      if (d) return d;
    }
    const r = String(a.release || "").localeCompare(String(b.release || ""));
    if (r) return r;
    return (a.epoch || 0) - (b.epoch || 0);
  }

  function normalize(data) {
    if (!data || !data.packages) return null;
    if (typeof data.schema === "number" && data.schema > 1) return null;
    const list = [];
    const pkgs = data.packages;
    const base = (sources[0] || source || "").replace(/\/+$/, "");
    if (Array.isArray(pkgs)) {
      for (const p of pkgs) {
        if (!p || !p.name) continue;
        const vs = Array.isArray(p.versions) ? p.versions.slice().sort(cmpVersion) : [];
        const v = vs.length ? vs[vs.length - 1] : null;
        list.push({
          name: p.name,
          summary: p.summary || "",
          license: p.license || "",
          version: v ? v.version : p.latest || "",
          release: v ? v.release : "",
          epoch: v ? v.epoch : 0,
          arch: v ? v.arch : "",
          size: v ? (v.kind === "bundle" ? v.bundle_size || v.sif_size : v.sif_size) : 0,
          cid: (v && v.ipfs_cid) || "",
          versions: new Set(vs.map((x) => x.version)).size,
          releases: vs.length,
          source: p.source_url || p.url || "",
          built_at: v ? v.built_at || "" : "",
          icon: "",
        });
      }
    } else if (typeof pkgs === "object") {
      for (const name of Object.keys(pkgs).sort()) {
        const p = pkgs[name] || {};
        const entries =
          p.versions && typeof p.versions === "object" ? Object.entries(p.versions) : [];
        entries.sort((a, b) => cmpVersion(a[1], b[1]));
        const latest = entries.length ? entries[entries.length - 1] : null;
        const v = latest ? latest[1] : null;
        const key = latest ? latest[0] : "";
        list.push({
          name: name,
          summary: p.summary || "",
          license: p.license || "",
          version: v ? v.version : "",
          release: v ? v.release : "",
          epoch: v ? v.epoch : 0,
          arch: v ? v.arch : "",
          size: v ? (v.kind === "bundle" ? v.bundle_size || v.sif_size : v.sif_size) : 0,
          cid: (v && v.ipfs_cid) || "",
          versions: new Set(entries.map((x) => x[1].version)).size,
          releases: entries.length,
          source: p.url || "",
          built_at: v ? v.built_at || "" : "",
          icon:
            v && v.icon_filename && base
              ? base +
                "/packages/" +
                encodeURIComponent(name) +
                "/" +
                encodeURIComponent(key) +
                "/" +
                encodeURIComponent(v.icon_filename)
              : "",
        });
      }
    } else {
      return null;
    }
    return { updated: data.updated || data.index_updated || "", list: list };
  }

  function fillCard(card, p, isNew) {
    card.dataset.package = p.name;
    card.dataset.search = (p.name + " " + (p.summary || "")).toLowerCase();
    const title = card.querySelector('[data-field="title"]');
    if (title) {
      title.textContent = p.name;
      // A package that appeared after the SSG build has no static page yet.
      // Link it to the search view instead of a 404 until the next rebuild.
      title.href = isNew
        ? linkPrefix + "search/?q=" + encodeURIComponent(p.name)
        : linkPrefix + "p/" + encodeURIComponent(p.name) + "/";
      if (isNew) card.dataset.runtimeNew = "1";
      else delete card.dataset.runtimeNew;
    }
    const img = card.querySelector(".card-icon");
    if (img) {
      const icon = safeHttp(p.icon);
      if (icon) {
        if (img.getAttribute("src") !== icon) {
          img.onerror = () => {
            img.onerror = null;
            if (placeholder) img.src = placeholder;
          };
          img.src = icon;
        }
      } else if (placeholder && img.getAttribute("src") !== placeholder) {
        img.onerror = null;
        img.src = placeholder;
      }
    }
    setField(card, "summary", p.summary);
    setField(card, "version", p.version);
    setField(card, "arch", p.arch);
    const lic = card.querySelector('[data-field="license"]');
    if (lic) {
      lic.textContent = p.license;
      lic.hidden = !p.license;
    }
    setField(card, "versions", String(p.versions));
    setField(card, "releases", String(p.releases));
    const src = card.querySelector('[data-field="source"]');
    if (src) {
      const href = safeHttp(p.source);
      if (href) {
        src.href = href;
        src.hidden = false;
      } else {
        src.removeAttribute("href");
        src.hidden = true;
      }
    }
    const start = card.querySelector('[data-field="start"]');
    if (start) {
      const cid = safeCid(p.cid);
      if (cid) {
        start.href = "appspec://" + cid;
        start.hidden = false;
      } else {
        start.removeAttribute("href");
        start.hidden = true;
      }
    }
  }

  function fillPage(p) {
    setField(page, "version", p.version + " (release " + p.release + ", epoch " + p.epoch + ")");
    setField(page, "arch", p.arch);
    setField(page, "license", p.license);
    setField(page, "size", size(p.size));
    const start = page.querySelector('[data-field="start"]');
    if (start) {
      const cid = safeCid(p.cid);
      if (cid) start.href = "appspec://" + cid;
      start.hidden = !cid;
    }
  }

  function gridList(model, scope) {
    const list = model.list.slice();
    const byBuiltAt = (a, b) =>
      String(b.built_at || "").localeCompare(String(a.built_at || "")) ||
      a.name.localeCompare(b.name);
    if (scope === "new") {
      return list.filter((p) => (p.releases || 0) <= 1).sort(byBuiltAt);
    }
    if (scope === "updated") {
      return list.filter((p) => (p.releases || 0) > 1).sort(byBuiltAt);
    }
    return list.sort((a, b) => a.name.localeCompare(b.name));
  }

  function fillGrid(grid, model) {
    const scope = grid.dataset.runtimeGrid || "all";
    const limit = parseInt(grid.dataset.runtimeLimit || "0", 10);
    const pageNo = parseInt(grid.dataset.runtimePage || "0", 10);
    const pageSize = parseInt(grid.dataset.runtimePageSize || "0", 10);
    let list = gridList(model, scope);
    if (pageNo > 0 && pageSize > 0) {
      list = list.slice((pageNo - 1) * pageSize, pageNo * pageSize);
    }
    if (limit > 0) list = list.slice(0, limit);
    const existing = Array.from(grid.querySelectorAll("[data-package]"));
    const byName = new Map();
    for (const card of existing) {
      if (card.dataset.package) byName.set(card.dataset.package, card);
    }
    const names = new Set();
    for (const p of list) {
      names.add(p.name);
      let card = byName.get(p.name);
      const isNew = !card;
      if (!card && tpl) {
        card = tpl.content.firstElementChild.cloneNode(true);
        grid.appendChild(card);
      }
      if (card) fillCard(card, p, isNew);
    }
    for (const card of Array.from(grid.querySelectorAll("[data-package]"))) {
      if (!names.has(card.dataset.package)) card.remove();
    }
    const section = grid.closest("[data-runtime-section]");
    if (section) section.hidden = grid.querySelectorAll("[data-package]").length === 0;
  }

  function updateCounts(list) {
    const versions = list.reduce((n, p) => n + (p.versions || 0), 0);
    const set = (key, value) => {
      for (const el of document.querySelectorAll('[data-count="' + key + '"]')) {
        el.textContent = String(value);
      }
    };
    set("packages", list.length);
    set("versions", versions);
    const fresh = list.filter((p) => (p.releases || 0) <= 1).length;
    set("new", fresh);
    set("updated", list.length - fresh);
  }

  function apply(model, force) {
    if (!force && model.updated && model.updated === lastUpdated) {
      setStatus(label.updated + " " + now());
      return;
    }
    for (const grid of grids) fillGrid(grid, model);
    if (page) {
      const p = model.list.find((x) => x.name === page.dataset.packagePage);
      if (p) fillPage(p);
    }
    updateCounts(model.list);
    lastUpdated = model.updated || lastUpdated;
    setStatus(label.updated + " " + now());
  }

  function schedule(extra) {
    clearTimeout(timer);
    const delay = refreshMs + (extra || 0);
    timer = setTimeout(() => {
      if (!document.hidden) tick(false);
    }, delay);
  }

  async function request(url, headers) {
    const ctrl = new AbortController();
    const abort = setTimeout(() => ctrl.abort(), 15000);
    try {
      return await fetch(url, {
        cache: "no-store",
        signal: ctrl.signal,
        headers: headers,
      });
    } finally {
      clearTimeout(abort);
    }
  }

  async function loadIndex(headers) {
    const list = bases();
    if (kind === "local" || !list.length) {
      return request(catalogHref, headers);
    }
    let last = null;
    for (const base of list) {
      const root = base.replace(/\/+$/, "");
      const candidates = ds.runtimeIndexRoot
        ? [root]
        : [root + "/index.json", root];
      for (const url of candidates) {
        try {
          const res = await request(url, headers);
          if (res.status === 304 || res.ok) return res;
          last = new Error("HTTP " + res.status);
        } catch (e) {
          last = e;
        }
      }
    }
    throw last || new Error("fetch failed");
  }

  async function tick(force) {
    if (busy) return;
    busy = true;
    setStatus(label.checking);
    let failed = false;
    try {
      const headers = { accept: "application/json" };
      if (etag) headers["if-none-match"] = etag;
      const res = await loadIndex(headers);
      if (res.status === 304) {
        if (banner) banner.hidden = true;
        failures = 0;
        setStatus(label.updated + " " + now());
        return;
      }
      if (!res.ok) throw new Error("HTTP " + res.status);
      if (res.headers && typeof res.headers.get === "function") {
        const next = res.headers.get("etag");
        if (next) etag = next;
      }
      const data = await res.json();
      try {
        localStorage.setItem("appspec-runtime:" + endpoint(), JSON.stringify(data));
      } catch (e) {
        /* storage disabled */
      }
      const model = normalize(data);
      if (!model) throw new Error("unsupported data");
      if (banner) banner.hidden = true;
      loaded = true;
      failures = 0;
      apply(model, force);
    } catch (e) {
      failed = true;
      failures = Math.min(failures + 1, 2);
      if (!loaded) storeLoad();
      if (banner) banner.hidden = false;
      setStatus(label.offline);
    } finally {
      busy = false;
      schedule(failed ? refreshMs * (1 << failures) : 0);
    }
  }

  function storeLoad() {
    try {
      const raw = localStorage.getItem("appspec-runtime:" + endpoint());
      if (!raw) return;
      const model = normalize(JSON.parse(raw));
      if (model) {
        loaded = true;
        apply(model, false);
      }
    } catch (e) {
      /* ignore corrupt cache */
    }
  }

  function setupServiceWorker(path) {
    const banner = document.getElementById("runtime-update");
    const show = () => {
      if (banner) banner.hidden = false;
    };
    navigator.serviceWorker
      .register(path)
      .then((reg) => {
        if (reg.waiting && navigator.serviceWorker.controller) show();
        reg.addEventListener("updatefound", () => {
          const installing = reg.installing;
          if (!installing) return;
          installing.addEventListener("statechange", () => {
            if (installing.state === "installed" && navigator.serviceWorker.controller) {
              show();
            }
          });
        });
      })
      .catch(() => undefined);
    const reload = document.getElementById("runtime-update-reload");
    if (reload) reload.addEventListener("click", () => window.location.reload());
  }

  if (refreshBtn) {
    refreshBtn.addEventListener("click", () => tick(true));
  }
  const swPath = ds.runtimeSw || "";
  if (swPath && "serviceWorker" in navigator) {
    setupServiceWorker(swPath);
  }
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) tick(false);
  });

  tick(false);
})();
