# Technical design — desktop storefront (pure Rust)

## Architecture

```
appspec site desktop (desktop-enabled build, pure Rust)
  ├── shared appspec::site data layer
  │     ├── config/resolution (site.toml + CLI + env)
  │     ├── source adapters (local / HTTP / IPNS / IPFS + gateway fallback)
  │     ├── catalog + presentation precedence
  │     ├── SitePackage / SiteModel / versions / search / i18n
  │     ├── markdown/plain-text events (pulldown-cmark, no raw HTML)
  │     ├── icons (repo/theSVG cache) + resvg rasterization
  │     └── data contract: catalog.json schema 1, search.json, feeds
  ├── backend worker (std::thread + channels; no UI blocking)
  │     ├── build/load model, refresh (ETag/index.updated)
  │     ├── gateway fallback/retry/backoff, last-known-good cache
  │     └── XDG cache/state
  └── pure-Rust GUI frontend
        ├── native window/event loop (iced or eframe + wgpu/software)
        ├── views: home/cards, package, versions, category/tag/letter,
        │     search, 404/fallback, language switcher
        ├── navigation stack (back/forward/reload/refresh/zoom)
        └── action bridge: external opener + appspec:// (in-process)
```

The desktop shell is a second frontend over the same `appspec::site` data
layer as the static site. It does not use WebKitGTK, WebView, Chromium,
Electron, GTK, Qt, Node.js, or an HTML/JS engine. HTML templates and
`runtime.js` are used only by the browser/site frontend.

## Key decisions

### 1. Pure-Rust frontend, opt-in build

- Desktop support is compiled behind an optional Cargo feature `desktop`
  (recommended) or an equivalent workspace member reusing `appspec::site`.
- Implemented GUI stack: `eframe`/`egui` 0.27 (winit + glow, pure-Rust
  windowing/render crates; X11/Wayland clients). No system
  WebView/WebKitGTK/GTK/Qt.
- Image decoding: existing `image` crate; SVG icons: `resvg`/`usvg` into
  textures; text shaping via the GUI stack's pure-Rust text backend.
- Default, static musl, SIF, `.deb`/`.rpm` builds do not enable the feature
  and keep their current dependency set/CLI. Without the feature,
  `appspec site desktop` returns a clear error and non-zero status.

### 2. One data layer, two frontends

Refactor `appspec::site` so HTML generation is a thin frontend over shared
model building:

- Shared: `config`, `source`, `catalog`, `model`, `i18n`, `markdown`,
  `nav`, `search`, version comparator, repo↔catalog precedence, URL
  allowlist, path/symlink checks, deterministic serialization of schema-1
  `data/catalog.json`, `search.json`, and feeds.
- Site frontend: existing minijinja templates/HTML/CSS/`runtime.js`, byte
  output unchanged.
- Desktop frontend: native Rust views over `SiteModel`/`PageModel`; same
  cards, facts, versions, categories/tags/letters, search, 404/fallback,
  languages, long descriptions and screenshots. Routes are mirrored as
  internal view identifiers/history entries (no URL bar).
- Parity is defined at the model/content/data-contract level (not HTML
  byte-identity): for the same inputs, packages, facts, presentation fields,
  i18n labels, search results, `catalog.json` schema 1 and `search.json`
  match `appspec site build`.

### 3. Configuration, cache and offline

- `site desktop` resolves config exactly like `site build` (`CLI > site.toml >
  defaults`, env vars, `--source`, `--root`, `--from`, `--catalog`, `--lang`,
  `--refresh`, `--ipns-gateway`, `--runtime`/`--no-runtime`, `--search`,
  `--thesvg`, `--base-url` where applicable).
- Output/cache: `--out` if given, otherwise a deterministic path under
  `$XDG_CACHE_HOME/appspec/site-desktop/<hash>` keyed by canonical
  config/source identity. Model build may also emit the static data
  contract/feeds into that directory for inspection/parity.
- Local source works entirely offline from the repository. Remote sources
  refresh in a worker thread; the last-known-good model is persisted in XDG
  cache and used on the next offline start with a stale/error banner.
- Build/config errors return non-zero with readable diagnostics and never
  open an empty window. `--no-runtime` disables background polling/live
  updates and opens the initial snapshot only.

### 4. Runtime refresh and gateway fallback

- Reuse the existing source adapter and HTTP/gateway code: ordered gateway
  list (first priority), fallback on unreachable/404/429/5xx/invalid
  response, retry/backoff, `[runtime] proxy`, `ETag`/`If-None-Match` and
  `index.updated` short-circuit (no UI re-render on 304).
- Reconciliation by package name: add new packages, update changed facts,
  remove/mark disappeared cards; search index rebuilt when model changes.
- Polling interval from `[runtime].refresh`; paused when the native window is
  minimized/hidden/inactive per GUI visibility events; resumed with immediate
  refresh on show. Manual refresh triggers an immediate fetch.
- Worker communicates with UI through channels; UI reports errors/stale
  state without blocking; 429/backoff preserves previous model.

### 5. Native navigation, links and actions

- Navigation stack stores internal view descriptors (route + locale +
  history); back/forward/reload work without a browser engine. Reload
  rebuilds model from current source/cache.
- URL handling:
  - internal route/view → navigate in-window;
  - `http`/`https`/`mailto` → validate against allowlist and delegate to the
    system opener (`xdg-open`/platform equivalent); never embed browser;
  - `appspec://` → parse with the existing CID+action parser and invoke the
    existing appspec run/install/scheme logic in-process (or same scheme
    handler), ignoring legacy extra query params; show progress/result/error
    in the window; refresh model after successful install when relevant.
- Reject any other scheme (`javascript:`, `file:`, etc.) in metadata-derived
  links; allowlist is `http`, `https`, `ipfs`, `ipns`, `appspec`, `mailto`.
  Browser-specific external routes (`ipfs`/`ipns`) are opened via configured
  gateway or system handler according to existing site behavior.

### 6. Window and desktop behavior

- Native window: title from site/page, min size, resize, standard close;
  geometry (size/position/maximized) persisted in XDG state per user/config.
- Back/forward/reload/data-refresh/zoom actions and shortcuts; close exits
  cleanly, stops worker threads and releases caches.
- Missing display/windowing backend or GPU/software fallback failure produces
  a clear non-zero error without hanging.

### 7. Security

- No HTML/JS execution path in desktop: Markdown rendered from
  `pulldown-cmark` events into native text/block elements; raw HTML stays
  escaped/disabled as text.
- Preserve URL allowlist, package-name regex, catalog/screenshot/icon path
  canonicalization (no traversal/symlink escape), and containment to
  canonical repository/catalog/cache/output roots.
- External opener and `appspec://` receive only validated values; no shell
  string interpolation; no arbitrary filesystem access beyond configured
  roots and XDG cache/state.
- No local HTTP server is needed for desktop rendering (native UI reads
  model/assets directly), so no network listener is opened.

### 8. Testing

- Parity tests: for fixture repo/catalog, shared model output and
  `catalog.json`/`search.json` from desktop path equal `site build` model
  (canonical JSON/sha256); rendered view snapshots/field projections match.
- Config/cache tests: flag precedence, deterministic cache path, stale
  rebuild, `--no-runtime`, missing source/build error, no-feature error.
- Navigation/action unit tests: internal vs external vs `appspec://` URLs,
  legacy query ignored, forbidden schemes rejected.
- Refresh/gateway tests reuse source/runtime tests (304 no rerender,
  reconciliation, ordered fallback, pause/resume).
- Security tests: XSS payloads remain inert text, path traversal/symlink
  escape rejected, opener allowlist.
- Smoke test builds `--features desktop` and launches under Xvfb where
  available; default/musl/SIF/package workflows remain unchanged.
