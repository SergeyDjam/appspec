/* appspec storefront runtime: fetch metadata, reconcile cards, self-update.
 * Vanilla JS, no frameworks. Untrusted values are written with textContent.
 */
(() => {
  "use strict";

  const body = document.body;
  const ds = body.dataset;
  if (!ds.runtimeRefresh) return;

  const kind = ds.runtimeKind || "local";
  const secure = window.location.protocol === "https:";
  const rawProxy = (ds.runtimeProxy || "").trim();
  const proxy = secure && rawProxy && !/^https:\/\//i.test(rawProxy) ? "" : rawProxy;
  const canProxy = secure && !!proxy;
  const rawSources = (ds.runtimeSources || "")
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  const sources = rawSources.filter(
    (s) => !secure || /^https:\/\//i.test(s) || canProxy,
  );
  let source = ds.runtimeSource || sources[0] || "";
  if (secure && /^http:\/\//i.test(source) && !canProxy) source = sources[0] || "";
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
  const startLabel = ds.runtimeStartLabel || "Start";
  const installLabel = ds.runtimeInstallLabel || "Install";
  const startHref = (cid) => "appspec://" + cid;
  const installHref = (cid, name, version) => {
    let href = "appspec://" + cid + "?=install";
    const repo = ds.runtimeRepo || "";
    if (repo && name && version) {
      href +=
        "&repo=" +
        encodeURIComponent(repo) +
        "&name=" +
        encodeURIComponent(name) +
        "&version=" +
        encodeURIComponent(version);
    }
    return href;
  };
  const setSchemeAction = (el, href) => {
    if (!el) return;
    if (href) {
      el.href = href;
      el.hidden = false;
    } else {
      el.removeAttribute("href");
      el.hidden = true;
    }
  };
  const size = (n) => {
    if (!n) return "";
    if (n < 1024) return n + " B";
    if (n < 1024 * 1024) return (n / 1024).toFixed(1) + " KiB";
    return (n / (1024 * 1024)).toFixed(1) + " MiB";
  };

  function proxied(url) {
    if (!canProxy || !/^http:\/\//i.test(url)) return url;
    if (proxy.indexOf("{url}") !== -1) {
      return proxy.replace("{url}", encodeURIComponent(url));
    }
    const sep = proxy.indexOf("?") !== -1 ? "&" : "?";
    return proxy + sep + "url=" + encodeURIComponent(url);
  }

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

  function normVersion(key, raw) {
    const v = raw || {};
    const size =
      v.kind === "bundle" ? v.bundle_size || v.sif_size || 0 : v.sif_size || 0;
    return {
      key: key || v.key || "",
      version: v.version || "",
      release: v.release || "",
      epoch: v.epoch || 0,
      arch: v.arch || "",
      kind: v.kind || "sif",
      sif_sha256: v.sif_sha256 || "",
      sif_size: v.sif_size || 0,
      bundle_size: v.bundle_size || 0,
      size: size,
      built_at: v.built_at || "",
      generator: v.generator || "",
      base_digest: v.base_digest || "",
      requires: Array.isArray(v.requires) ? v.requires : [],
      provides: Array.isArray(v.provides) ? v.provides : [],
      ipfs_cid: v.ipfs_cid || "",
    };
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
        const vs = (Array.isArray(p.versions) ? p.versions : [])
          .map((x) => normVersion(x && (x.key || x.version + "-" + x.release), x))
          .sort(cmpVersion);
        const v = vs.length ? vs[vs.length - 1] : null;
        list.push({
          name: p.name,
          display_name: p.display_name || "",
          summary: p.summary || "",
          license: p.license || "",
          version: v ? v.version : p.latest || "",
          release: v ? v.release : "",
          epoch: v ? v.epoch : 0,
          arch: v ? v.arch : "",
          kind: v ? v.kind : "sif",
          size: v ? v.size : 0,
          cid: v ? v.ipfs_cid : "",
          versions: new Set(vs.map((x) => x.version)).size,
          releases: vs.length,
          source: p.source_url || p.url || "",
          built_at: v ? v.built_at : "",
          sha256: v ? v.sif_sha256 : "",
          generator: v ? v.generator : "",
          base_digest: v ? v.base_digest : "",
          requires: v ? v.requires : [],
          provides: v ? v.provides : [],
          icon: "",
          versions_list: vs,
          latestKey: v ? v.key : "",
        });
      }
    } else if (typeof pkgs === "object") {
      for (const name of Object.keys(pkgs).sort()) {
        const p = pkgs[name] || {};
        const entries =
          p.versions && typeof p.versions === "object" ? Object.entries(p.versions) : [];
        entries.sort((a, b) => cmpVersion(a[1], b[1]));
        const rawLatest = entries.length ? entries[entries.length - 1] : null;
        const key = rawLatest ? rawLatest[0] : "";
        const raw = rawLatest ? rawLatest[1] : null;
        const vs = entries.map(([k, x]) => normVersion(k, x));
        const v = vs.length ? vs[vs.length - 1] : null;
        list.push({
          name: name,
          display_name: p.display_name || "",
          summary: p.summary || "",
          license: p.license || "",
          version: v ? v.version : "",
          release: v ? v.release : "",
          epoch: v ? v.epoch : 0,
          arch: v ? v.arch : "",
          kind: v ? v.kind : "sif",
          size: v ? v.size : 0,
          cid: v ? v.ipfs_cid : "",
          versions: new Set(vs.map((x) => x.version)).size,
          releases: vs.length,
          source: p.url || "",
          built_at: v ? v.built_at : "",
          sha256: v ? v.sif_sha256 : "",
          generator: v ? v.generator : "",
          base_digest: v ? v.base_digest : "",
          requires: v ? v.requires : [],
          provides: v ? v.provides : [],
          icon:
            raw && raw.icon_filename && base
              ? base +
                "/packages/" +
                encodeURIComponent(name) +
                "/" +
                encodeURIComponent(key) +
                "/" +
                encodeURIComponent(raw.icon_filename)
              : "",
          versions_list: vs,
          latestKey: key,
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
      title.textContent = p.display_name || (isNew ? p.name : title.textContent || p.name);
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
      if (!img.dataset.runtimeIconOriginal) {
        img.dataset.runtimeIconOriginal =
          img.getAttribute("src") || placeholder || "";
      }
      const original = img.dataset.runtimeIconOriginal;
      const icon = safeHttp(proxied(p.icon));
      if (icon) {
        if (img.getAttribute("src") !== icon) {
          img.onerror = () => {
            img.onerror = null;
            if (original) img.src = original;
          };
          img.src = icon;
        }
      } else if (isNew) {
        const fb = original || placeholder;
        if (fb && img.getAttribute("src") !== fb) {
          img.onerror = null;
          img.src = fb;
        }
      } else if (original && img.getAttribute("src") !== original) {
        img.onerror = null;
        img.src = original;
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
    const cid = safeCid(p.cid);
    setSchemeAction(
      card.querySelector('[data-field="start"]'),
      cid ? startHref(cid) : "",
    );
    setSchemeAction(
      card.querySelector('[data-field="install"]'),
      cid ? installHref(cid, p.name, p.latestKey || p.version) : "",
    );
  }

  function setAll(field, value) {
    for (const el of document.querySelectorAll('[data-field="' + field + '"]')) {
      el.textContent = value == null ? "" : String(value);
    }
  }

  function versionRow(pkg, v, withLatest) {
    const tr = document.createElement("tr");
    const first = document.createElement("td");
    const link = document.createElement("a");
    link.href =
      linkPrefix +
      "p/" +
      encodeURIComponent(pkg.name) +
      "/v/" +
      encodeURIComponent(v.key) +
      "/";
    link.textContent = (v.version || "") + "-" + (v.release || "");
    first.appendChild(link);
    if (withLatest && v.key === pkg.latestKey) {
      first.appendChild(document.createTextNode(" "));
      const badge = document.createElement("span");
      badge.className = "badge accent";
      badge.textContent = ds.runtimeLatest || "latest";
      first.appendChild(badge);
    }
    tr.appendChild(first);
    for (const text of [v.arch || "", v.built_at || "", size(v.size)]) {
      const td = document.createElement("td");
      td.textContent = text;
      tr.appendChild(td);
    }
    const actions = document.createElement("td");
    actions.className = "version-actions";
    const cid = safeCid(v.ipfs_cid);
    if (cid) {
      const start = document.createElement("a");
      start.className = "btn-small primary";
      start.href = startHref(cid);
      start.textContent = startLabel;
      actions.appendChild(start);
      const install = document.createElement("a");
      install.className = "btn-small";
      install.href = installHref(cid, pkg.name, v.key);
      install.textContent = installLabel;
      actions.appendChild(install);
    }
    tr.appendChild(actions);
    return tr;
  }

  function fillPage(p) {
    if (!page) return;
    const versions = (p.versions_list || []).slice().reverse();
    const currentKey = page.dataset.packageVersion || "";
    const v =
      (currentKey && versions.find((x) => x.key === currentKey)) ||
      (versions.length ? versions[0] : null);
    if (!v) return;

    const title = page.querySelector('[data-field="title"]');
    if (title && p.display_name) title.textContent = p.display_name;
    const summary = page.querySelector('[data-field="summary"]');
    if (summary) {
      summary.textContent = p.summary || "";
      summary.hidden = !p.summary;
    }
    setField(page, "version-badge", v.version);
    setField(page, "arch-badge", v.arch);
    const licenseBadge = page.querySelector('[data-field="license-badge"]');
    if (licenseBadge) {
      licenseBadge.textContent = p.license || "";
      licenseBadge.hidden = !p.license;
    }
    const kindBadge = page.querySelector('[data-field="kind-badge"]');
    if (kindBadge) kindBadge.hidden = v.kind !== "bundle";

    setAll("version", v.version + " (release " + v.release + ", epoch " + v.epoch + ")");
    setAll("arch", v.arch);
    setAll("license", p.license || "");
    setAll("size", size(v.size));
    setAll("kind", v.kind || "");
    setAll("sha256", v.sif_sha256 || "");
    setAll("built", v.built_at || "");
    setAll("generator", v.generator || "");
    setAll("base", v.base_digest || "");
    setAll("requires", (v.requires || []).join(", "));
    setAll("provides", (v.provides || []).join(", "));

    const cid = safeCid(v.ipfs_cid);
    setSchemeAction(
      document.querySelector('[data-field="start"]'),
      cid ? startHref(cid) : "",
    );
    setSchemeAction(
      document.querySelector('[data-field="install"]'),
      cid ? installHref(cid, p.name, v.key) : "",
    );
    const ipfs = document.querySelector('[data-field="ipfs"]');
    if (ipfs) {
      const cid = safeCid(v.ipfs_cid);
      if (cid) {
        ipfs.href = "https://ipfs.io/ipfs/" + cid;
        ipfs.hidden = false;
      } else {
        ipfs.removeAttribute("href");
        ipfs.hidden = true;
      }
    }

    const recent = document.querySelector('[data-runtime-versions="recent"]');
    let older = document.querySelector('[data-runtime-versions="older"]');
    let olderBox = document.querySelector("[data-runtime-older]");
    if (!olderBox && versions.length > 3 && recent) {
      const recentTable = recent.closest("table");
      const section = recent.closest(".versions-section");
      if (recentTable && section) {
        olderBox = document.createElement("details");
        olderBox.className = "versions-spoiler";
        olderBox.setAttribute("data-runtime-older", "");
        const summary = document.createElement("summary");
        summary.setAttribute("data-runtime-older-summary", "");
        olderBox.appendChild(summary);
        const table = document.createElement("table");
        table.className = "versions-table";
        const head = recentTable.querySelector("thead");
        if (head) table.appendChild(head.cloneNode(true));
        older = document.createElement("tbody");
        older.setAttribute("data-runtime-versions", "older");
        table.appendChild(older);
        olderBox.appendChild(table);
        recentTable.insertAdjacentElement("afterend", olderBox);
      }
    }
    if (recent) {
      recent.textContent = "";
      for (const item of versions.slice(0, 3)) recent.appendChild(versionRow(p, item, true));
    }
    if (older) {
      older.textContent = "";
      for (const item of versions.slice(3)) older.appendChild(versionRow(p, item, false));
    }
    const olderSummary = document.querySelector("[data-runtime-older-summary]");
    const olderCount = Math.max(0, versions.length - 3);
    if (olderSummary) {
      olderSummary.textContent =
        (ds.runtimeOlderLabel || "Previous versions") + " (" + olderCount + ")";
    }
    if (olderBox) olderBox.hidden = versions.length <= 3;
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
    if (grid.dataset.runtimeMode === "update") {
      const byName = new Map(model.list.map((p) => [p.name, p]));
      for (const card of Array.from(grid.querySelectorAll("[data-package]"))) {
        const p = byName.get(card.dataset.package);
        if (p) fillCard(card, p, false);
      }
      return;
    }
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
      return await fetch(proxied(url), {
        cache: "no-store",
        signal: ctrl.signal,
        headers: headers,
      });
    } finally {
      clearTimeout(abort);
    }
  }

  async function fetchCandidate(url, headers) {
    const res = await request(url, headers);
    if (res.status === 304) return { notModified: true, res: res };
    if (!res.ok) throw new Error("HTTP " + res.status);
    let data;
    try {
      data = await res.json();
    } catch (e) {
      throw new Error("invalid JSON");
    }
    const model = normalize(data);
    if (!model) throw new Error("unsupported data");
    return { res: res, data: data, model: model };
  }

  async function loadIndex(headers) {
    const list = bases();
    if (kind === "local" || !list.length) {
      return fetchCandidate(catalogHref, headers);
    }
    let last = null;
    for (const base of list) {
      const root = base.replace(/\/+$/, "");
      const candidates = ds.runtimeIndexRoot
        ? [root]
        : [root + "/index.json", root];
      for (const url of candidates) {
        try {
          return await fetchCandidate(url, headers);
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
      const hit = await loadIndex(headers);
      if (hit.notModified) {
        if (banner) banner.hidden = true;
        failures = 0;
        setStatus(label.updated + " " + now());
        return;
      }
      const res = hit.res;
      const data = hit.data;
      const model = hit.model;
      if (res.headers && typeof res.headers.get === "function") {
        const next = res.headers.get("etag");
        if (next) etag = next;
      }
      try {
        localStorage.setItem("appspec-runtime:" + endpoint(), JSON.stringify(data));
      } catch (e) {
        /* storage disabled */
      }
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
