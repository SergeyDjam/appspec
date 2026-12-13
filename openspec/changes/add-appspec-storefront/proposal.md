# Add appspec storefront (ТЗ)

> **Статус (2026-12-12):** change слит в `appspec`: код — `src/site/`,
> данные — `assets/`, `templates/site/`, `i18n/`, команда — `appspec site`.
> Standalone-проект больше не нужен.

## Why

`appspec repo` уже хранит полные метаданные пакетов (`index.json`,
`meta.json`, `spec.appspec`, icons, bundle manifests, signatures), but the only
way to see it is CLI commands `repo ls/show/search`. There is no browsable
catalog, no screenshots, no categories — while the closest product analogue,
AppImageHub (`appimage.github.io`), is a static site generated from a metadata
catalog and hosted on GitHub Pages.

The sessions and sources of the `appspec` project confirm that all required
data already exists in the repository and that previous work (E1–E10, IPFS,
icons, bundles) never produced a presentation layer. A new capability is needed
that reads repository metadata and generates a static storefront without
changing the repository itself.

## Goals

1. `appspec site init` scaffolds the site and records initial settings: the
   metadata source (local repository, HTTP URL or IPNS name) and the refresh
   interval.
2. `appspec site build` generates a complete static shell from `appspec repo`
   metadata plus a separate presentation catalog with one CLI command.
3. The site fetches repository metadata at runtime, over HTTP or IPNS via an
   HTTP gateway, and builds package cards and descriptions from those same
   fields.
4. The site updates itself: it polls the source on `refresh`, compares
   `index.updated`/ETag and re-renders changed cards and facts without a
   rebuild or a full page reload.
5. The catalog's package set equals the set of packages in `index.json`: every
   repository package has a card, and packages outside the index never appear.
6. Each card shows the latest version, version and release counts, arch,
   license, a source link and a "Start" button linking to `appspec://<CID>`
   (the handler downloads and runs the package).
7. Make every package page factual: version, release, arch, license, sizes,
   sha256, `built_at`, IPFS CID, dependencies, bundle composition and commands.
8. Enrich pages with screenshots, long descriptions, categories, tags and
   links from a catalog that cannot override factual metadata.
9. Generate both `en` (primary) and `ru` locales in v1, without translating
   factual metadata.
10. Keep the static shell fully usable without JavaScript; the runtime is
    progressive enhancement (live updates and search are config-gated).
11. Produce deterministic, drift-checkable static output suitable for GitHub
    Pages, while the runtime consumes the same data contract.
12. Develop in a separate project that can be mechanically merged into
    `appspec` as `src/site/`.

## Non-goals

- Payments, accounts, carts, ratings or any dynamic backend.
- Server-side runtime: all refresh logic runs in the browser.
- Native `ipns://` resolution: IPNS is resolved through a configurable HTTP
  gateway or DNSLink.
- Copying SIF blobs into the static output.
- Mutating the repository or rebuilding packages.
- Machine translation of repository metadata.
- Replacing `appspec repo serve` or its HTTP API.
- Any JavaScript framework.

## What changes

**ADDED — `appspec site` command surface.** `init`, `build` and `check`
subcommands, `--source`, `--refresh`, `--ipns-gateway`, `--runtime`/
`--no-runtime`, `--root`/`--from`, `--catalog`, `--out`, `--base-url`,
`--lang`, `--strict`, `--check`, `--clean`, `--search`, `--json`. Reason: a
single reproducible entry point. Impact: new CLI surface; no existing command
changes.

**ADDED — scaffold and initial settings (`init`).** `appspec site init` writes
`site.toml` with the metadata source (local/HTTP/IPNS), the IPNS gateway, the
refresh interval, languages and output layout, plus the template/asset
skeleton. It is idempotent and overwrites only with `--force`. Reason: the
site must be born configured, not hand-edited.

**ADDED — runtime data layer.** A vanilla-JS `runtime.js` fetches
`data/catalog.json` or `index.json`/`meta.json` over HTTP or IPNS (via a
gateway), builds package cards and descriptions, and updates facts in place.
No frameworks; DOM APIs only; untrusted values escaped. Reason: the site is
not purely static and must read the repository at runtime.

**ADDED — self-update.** Polling on `refresh` with `ETag`/`index.updated`,
pause on hidden tabs, backoff on errors, last-known-good cache, a manual
refresh control and an "updated N minutes ago" indicator; an optional service
worker updates the shell. Reason: requirement 3.

**ADDED — repository source adapter.** Local root, HTTP and IPNS (HTTP
gateway) reading of `index.json`, per-package `meta.json`, icon, spec and
manifest; latest-version selection via `(version, release, epoch)`;
fail-closed signature verification; `--index-only` fallback. Reason:
`IndexPackage.summary` is taken from the first meta found, not from latest.
Impact: output depends on per-package meta files.

**ADDED — presentation catalog.** `catalog/<name>/catalog.toml`,
`description.md`, `screenshots/` and `i18n/<lang>.toml`, with a strict
precedence rule: repo owns facts, catalog owns presentation. Reason: the SIF
has no screenshots/categories. Impact: a new directory convention.

**ADDED — page model and rendering.** Index, package, version, category, tag,
letter and 404 pages from minijinja templates; Markdown rendered at build
time; HTML autoescape; CSS `:target` screenshot gallery with zero JS.
Reason: AppImageHub-like browsing. Impact: many static files per build.

**ADDED — navigation.** Featured, newest, categories, tags, alphabet and
static pagination so that filtering works without JS. Impact: page count grows
linearly with catalog size.

**ADDED — localization.** `en`/`ru` dictionaries, catalog locale overrides,
`lang` and `hreflang` attributes, a visible no-JS language switcher and a
bilingual sitemap. Reason: confirmed requirement. Impact: two output trees.

**ADDED — determinism and reporting.** Sorted serialization, no `now()`,
`--check`, `--clean` and `--json` report. Reason: CI drift detection and
reproducible Pages deployments. Impact: output must be byte-stable.

**ADDED — quality gates.** XSS escaping, URL scheme allowlist, path traversal
protection, accessibility budgets, performance budgets, SEO metadata.
Reason: untrusted metadata becomes HTML. Impact: validation failures become
build failures under `--strict`.

**ADDED — fallback icons from theSVG.** Opt-in `--thesvg` / `[icons].thesvg`
resolves missing icons through the theSVG manifest (slug, aliases, suffix
normalization), validates the SVG, caches manifest and icons by pinned ref, and
writes `assets/icons/ATTRIBUTION.txt`. Reason: packages without repository
icons currently render empty placeholders.

**ADDED — deployment.** GitHub Pages workflow and Gitea Actions mirror,
`--base-url` support, `404.html`, `robots.txt`, `sitemap.xml`, `.nojekyll`,
documented CORS requirements for the HTTP source and a CSP `connect-src`
limited to configured origins.

**ADDED — separate project with merge path.** Standalone `appspec-site`
binary and `src/site/` module, plus `MERGE.md`. After release the module is
copied into `appspec`, artifacts stay in `appspec-storefront` as history.

## Impact

- New repository: `/config/legacy/home/projects/appspec-storefront`.
- New dependency: `pulldown-cmark` (all others already exist in `appspec`).
- No changes to `appspec` source until the merge step.
- Potential small fix in `appspec/src/repo/server.rs`: MIME by file extension
  for `.png`/`.svg` (optional; site generation copies bytes anyway).
- Documentation: `TZ.md`, `MERGE.md`, `docs/site.md` after merge, CHANGELOG.

## Acceptance criteria

- AC-1: `appspec site build` on the fixture repo produces the expected tree;
  a second run produces byte-identical files.
- AC-2: every `index.json` entry has a page or an explicit skip reason; under
  `--strict` any skip is an error.
- AC-3: icons and screenshots are copied/resized; every `<img>` has non-empty
  `alt`.
- AC-4: raw HTML, `javascript:` URLs, `../` package names and symlink escapes
  are rejected/escaped.
- AC-5: `--check` is green on current output and red after an index change;
  it never writes to the output directory.
- AC-6: the static shell is navigable without JavaScript; with the runtime
  enabled there is a framework-free `runtime.js`; `--no-runtime` produces no
  `.js`.
- AC-7: both locales are generated: primary at `/`, `ru` at `/ru/`; each page
  has correct `lang`, `hreflang` and a visible language switcher.
- AC-8: `sitemap.xml` lists all pages in both locales, including alternates;
  `404.html`, `robots.txt`, `.nojekyll` are present.
- AC-9: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test` pass.
- AC-10: local builds make no network calls when built with `--no-runtime`.
- AC-11: `appspec site init` writes the scaffold and a `site.toml` with the
  source and refresh interval; a second run is idempotent and overwrites only
  with `--force`.
- AC-12: the runtime reads HTTP and IPNS-via-gateway sources, refreshes cards
  on the configured interval and survives source outages.
- AC-13: new packages appear and removed packages disappear (or are marked)
  without a page reload.
- AC-14: CSP limits `connect-src` to configured origins; runtime rendering
  escapes untrusted data (XSS test).
- AC-15: polling pauses on hidden tabs; manual refresh and the "updated N
  minutes ago" indicator work.
- AC-16: the card/page set equals the package set in `index.json`; packages
  outside the index are never shown.
- AC-17: each card shows the latest version, version/release counts, arch and
  license, and links to version history when more than one exists.
- AC-18: each card has a source button when a URL is known and a "Start"
  button linking to `appspec://<cid>` when a CID exists; `javascript:` never
  passes.
- AC-11: `src/site/` has no imports from the standalone wrapper, so
  `MERGE.md` steps are mechanical.

## Open decisions

None blocking. Deferred to later phases:

1. Search implementation details (single small JS file, no framework).
2. Additional locales beyond `en`/`ru`.
3. RSS/Atom feed and external theming.
4. Whether to publish the catalog as a submodule or a separate checkout.
