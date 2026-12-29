# Technical design

## Standalone layout (before merge)

```
appspec-storefront/
├── Cargo.toml                 # package appspec-site
├── src/
│   ├── main.rs                # thin clap wrapper → site::run
│   └── site/                  # merge target, no wrapper imports
│       ├── mod.rs             # run(cmd) -> Result<i32>
│       ├── cli.rs             # SiteCommand / BuildArgs / CheckArgs
│       ├── config.rs          # site.toml loader + CLI override
│       ├── model.rs           # SitePackage, VersionView, PageModel
│       ├── source.rs          # local root / HTTP / signature / latest
│       ├── catalog.rs         # catalog.toml / screenshots / i18n overlay
│       ├── i18n.rs            # en.toml, ru.toml, t("key")
│       ├── markdown.rs        # pulldown-cmark + sanitizer
│       ├── render.rs          # minijinja environment + autoescape
│       ├── assets.rs          # CSS/SVG/PNG copy + thumbnails
│       ├── nav.rs             # categories, tags, letters, pagination
│       ├── output.rs          # atomic writes, --check, --clean
│       └── report.rs          # --json report
├── templates/site/*.html.j2
├── i18n/{en,ru}.toml
└── tests/fixtures/site/{repo,catalog,expected}
```

Dependency rule: `main.rs → site::mod → (cli, config, model, source, catalog,
i18n, markdown, render, assets, nav, output, report)`. Leaf modules never
import `main.rs`; this is what makes the merge mechanical (see `MERGE.md`).

## Key decisions

### 1. Rust module, not a separate Go binary

The input model is already Rust (`MetaV1`, `IndexV1`, `ver_key`), signatures use
`ed25519-dalek`, templates use `minijinja`, thumbnails use `image`. A Go port
would duplicate all of that and drift. The standalone binary exists only to
develop independently; the final home is `appspec/src/site/`.

### 2. Two sources, asymmetric authority

- Repository: `name`, version/release/epoch, `arch`, `kind`, hashes, sizes,
  `built_at`, `generator`, `base_digest`, `requires/provides/conflicts`,
  IPFS CID, icon bytes, spec, manifest, refs/tags.
- Catalog: `display_name`, `summary`, `description`, categories, tags,
  `featured`, `rank`, accent, screenshots, links, presentation icon.

A catalog field that tries to set a factual value is a validation error, not
a silent override. A mismatched `license` in the catalog is a warning, or an
error with `--strict`.

### 3. Version resolution

Latest is computed with `version` compared component-wise numerically, then
`release`, then `epoch` — the same comparator as `IndexVersion::sort_key()`.
`IndexPackage.summary` is ignored because `index_build::rebuild_all` fills it
from the first directory entry rather than the latest version. The generator
reads `meta.json` per version and stores `SitePackage::latest` + `versions`.

For IPFS or any source without per-package meta, `--index-only` produces
pages from `index.json` and records `meta_missing` in the report.

### 4. Data flow

```
repo source ──┐
              ├─► SitePackage[] ─► locale overlay ─► PageModel[] ─► templates ─► public/
catalog ──────┘                                        │
                                                       └─► catalog.json / search.json
                                                              │
browser runtime ◄── HTTP / IPNS gateway ◄─────────────────────┘
     │
     └─► re-render cards and facts in place (ETag / index.updated)
```

The build pipeline is a pure function. No writes to the repository. `--root`
builds read the filesystem; `--from` downloads into a sha256-keyed cache; cache
misses never change output bytes. The runtime reads the same data contract
(`data/catalog.json`, schema 1) or the raw `index.json`/`meta.json` and applies
the same repo↔catalog precedence.

### 5. Rendering

- `minijinja` environment with `set_auto_escape_callback` returning `true`
  for `.html`/`.htm` templates; all interpolation is escaped.
- `pulldown-cmark` with tables, strikethrough, task lists and footnotes.
  `Event::Html` is converted to escaped `Event::Text`; URL schemes are
  allowlisted (`http`, `https`, `ipfs`, `ipns`, `appspec`, `mailto`).
- One `base.html.j2` with blocks; `macros.j2` for cards, badges, version table,
  language switcher. Templates are compiled with `include_str!` before merge
  and moved to `appspec/templates/site/` after merge.
- Screenshot gallery: anchors `#shot-N` plus `:target` overlay CSS. No JS.
- CSS: single file, CSS custom properties, `prefers-color-scheme` and
  `prefers-reduced-motion`; no external fonts or CDN.

### 6. Localization

- `i18n/en.toml`, `i18n/ru.toml` hold UI strings, no package data.
- `--lang en,ru` (default `languages = ["en", "ru"]`); the first entry is
  primary. Primary pages are written at the root, other locales under
  `<lang>/` with identical relative routes.
- Catalog may supply `i18n/<lang>.toml` for `display_name`, `summary` and
  screenshot captions, and `i18n/<lang>.description.md`. Missing translation
  falls back to primary with a warning; `--strict` makes it an error.
- Factual values (version, arch, license, hashes, dates, `appspec …` commands)
  are never translated.
- Every page declares `lang` and `<link rel="alternate" hreflang>` for the
  same page in the other locale; a visible switcher uses plain links.
- `sitemap.xml` contains both URL sets with `xhtml:link` alternates.

### 7. Output and determinism

- All collections sorted: packages by name, versions by comparator, categories
  and tags by slug, screenshots by manifest order (stable), languages by
  config order.
- No `now()`; dates come from `index.updated` and `built_at`.
  `SOURCE_DATE_EPOCH` is honoured if a build date must be emitted.
- `catalog.json` uses `serde_json::to_vec_pretty` over `BTreeMap` structures.
- Per-file atomic writes (`tmp` + rename) inside `--out`; `--clean` only
  removes files under the canonicalized output root.
- `--check` renders into memory/temp and compares file list + sha256; exit 1
  on drift and no writes to the declared output.

### 8. Security and quality gates

- URL allowlist, HTML escaping, catalog symlink canonicalization, package name
  regex `^[a-z0-9][a-z0-9._-]*$`.
- CSP meta tag with `script-src 'self'` when the runtime/search is enabled,
  `script-src 'none'` otherwise; `connect-src` includes `'self'` and the
  configured source origins.
- The runtime uses DOM APIs and text nodes, never `innerHTML` with untrusted
  data; Markdown at runtime goes through the same scheme allowlist.
- Every `<img>` must have non-empty `alt`; in strict mode missing `alt` fails.
- Budgets: CSS ≤ 30 KiB, package HTML ≤ 150 KiB, runtime ≤ 20 KiB,
  search ≤ 5 KiB, total JS ≤ 25 KiB.
- Sitemap, 404, robots, OpenGraph/Twitter and JSON-LD `SoftwareApplication`.

### 10. Static shell plus client runtime

The site is a static shell (SSG) plus a framework-free runtime:

- SSG output is the first paint, the SEO surface and the no-JS fallback.
- `runtime.js` is emitted only when the runtime is enabled (default for
  hosted builds); `--no-runtime` reproduces the pure static output.
- The runtime never becomes the source of truth for facts: it reuses the
  build model and the same precedence rules, so SSG and runtime cannot drift
  semantically.

### 11. IPNS through an HTTP gateway

Browsers cannot resolve `ipns://`. The config accepts `ipns://<name>` (and a
bare IPNS name) and maps it to `https://<gateway>/ipns/<name>/…`; the gateway
is configurable (`[source].ipns_gateway`, default `https://ipfs.io`) and may be
a local node. DNSLink names work through the same path. Responses are cached
with `ETag`/`If-None-Match`; on timeout or gateway errors the runtime falls
back to the last-known-good model and shows a banner.

### 12. Runtime data contract and reconciliation

- `index.json` defines the catalog composition: the card set is exactly the
  package set in the index. `meta.json` enriches version facts and
  descriptions but never adds or removes packages.
- `data/catalog.json` (schema 1) is the compact browser model: packages,
  versions, facts, presentation fields, asset hrefs, and derived card fields
  (latest version, version/release counters).
- The runtime compares `index.updated`/ETag; unchanged → no DOM work.
- Changed packages are reconciled by name: update cards and facts, insert new
  packages, remove or mark disappeared ones. Unknown packages discovered at
  runtime link to the existing 404/runtime fallback page, which renders the
  package from fetched metadata.
- A higher `schema` than supported is a hard stop for the runtime: banner plus
  SSG base, never a broken page.

Card actions: a source link (`catalog.links.source` or repo `url`), a
"Start" button linking to `appspec://<cid>` and an "Install" button linking to
`appspec://<cid>?=install` when an IPFS CID is present. Start downloads and
runs the SIF directly; Install pulls/installs the package into the user scope
and launches it (network sources add `repo`, `name`, `version` query
parameters). Every version row in the history exposes the same two actions.
Missing URL/CID hides the corresponding control. The `appspec` scheme joins
the URL allowlist.

### 13. Self-update and optional service worker

- Polling interval comes from `site.toml` (`[runtime].refresh`, default
  `60m`); it pauses on `document.hidden`, backs off on errors and supports a
  manual refresh button and an "updated N minutes ago" indicator.
- With `[runtime].service_worker = true`, `sw.js` precaches the same-origin
  shell (HTML/CSS/JS/icons) with a versioned cache, serves cache-first with a
  background revalidation and prompts when a new shell version is available.
  It never caches other origins.

### 9. Verification strategy

- **Unit tests:** slugification, merge precedence, Markdown sanitizer, URL
  allowlist, version comparator, path safety, i18n fallback.
- **Fixture tests:** tiny repo (2 packages, 3 versions, icons, one bundle) and
  a catalog with screenshots and `i18n/ru.toml`.
- **Golden tests:** generated tree compared to `tests/fixtures/site/expected`.
- **Integration:** local source, HTTP source via a local test server, invalid
  signature, `--index-only`, `--check` drift.
- **Runtime:** `runtime.js` unit logic (IPNS URL mapping, ETag handling,
  reconciliation add/update/remove, schema guard, XSS escaping), plus a
  headless/browser smoke test that fetches a mocked HTTP source and refreshes
  cards without reload.
- **Scaffold:** `init` into an empty dir → configured `site.toml` →
  `build` → `check`; a second `init` is idempotent and `--force` overwrites.
- **CI:** `cargo fmt --check`, `clippy -D warnings`, `cargo test`, site fixture
  build, internal-link check; Pages deploy job gated on main.

## Merge strategy

Documented in `../../MERGE.md`: keep `src/site/` free of wrapper imports, copy
it into `appspec/src/site/`, add `Cmd::Site`, replace local metadata structs
with `crate::repo::meta` types, move templates/i18n/tests/openspec, delete the
standalone wrapper, archive the OpenSpec change.
