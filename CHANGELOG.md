# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.6.54] - 2027-01-02

### Added

- **Release SIF artifacts for `appspec-mcp` and `appspec-site`.** The tag-only
  `sif` job in `ci.yml` now downloads the x86_64 static musl tarballs from
  `build-musl` and builds three SIFs: `appspec-<version>.sif` from
  `appspec.appspec`, `appspec-mcp-<version>.sif` from
  `examples/appspec-mcp.appspec`, and `appspec-site-<version>.sif` from
  `examples/appspec-site.appspec`. All three are smoke-tested with
  `apptainer`, uploaded in the `appspec-sif` artifact with `.sha256`, included
  in the release `SHA256SUMS`, and attached to the GitHub Release.
- **Local files in `[build.source].url` for static/site/full templates.** When
  `url` has no scheme (`://`), `Dockerfile.static.j2`,
  `Dockerfile.appspec-site.j2` and `Dockerfile.full.j2` use `COPY` from the
  build context instead of `wget`. Release CI uses this to build the example
  SIFs from the local tarballs before the release assets are published.
- **`appspec-desktop` release artifact and SIF.** `examples/appspec-desktop.appspec`
  builds `appspec-desktop-<version>.sif` from the desktop-enabled glibc
  tarball (`releases/download/v%{version}/appspec-desktop-<version>-linux-x86_64.tar.gz`)
  on a Debian bookworm `full` rootfs with GL/X11/Wayland/fonts packages.
  `ci.yml` now builds `appspec --features desktop` on x86_64, packages it with
  `scripts/package-desktop-release.sh` as
  `appspec-desktop-<version>-linux-x86_64.tar.gz`, uploads
  `appspec-desktop-x86_64`, builds/smoke-tests `appspec-desktop-<version>.sif`
  in the `sif` job and publishes both the tarball and SIF (with checksums) in
  GitHub Releases. `desktop-check` compiles the desktop feature on CI.

- **Pure-Rust desktop storefront (`appspec site desktop`).** Opt-in feature
  `desktop` opens the same storefront in a native `eframe`/`egui` window
  (winit/glow, no WebKitGTK/WebView/GTK/Qt/Chromium/Node) over the shared
  `appspec::site` model. Supports the same config/sources, i18n en/ru,
  versions, catalog presentation, search, Markdown, icons (`resvg`),
  screenshots (`image`), background refresh/ETag/gateway fallback,
  last-known-good XDG cache, `--no-runtime`, internal history, external
  links via system opener, and `appspec://CID` / `?=install` via the existing
  CLI action logic. Default, static musl, SIF and package builds do not pull
  GUI dependencies; without the feature the command prints a clear error.

### Changed

- `examples/appspec-site.appspec` now uses versioned
  `sif_file = "%{name}-%{version}.sif"`; example `appspec-*.appspec` versions
  are synchronized with the release.

## [0.6.53] - 2027-01-02

### Added

- **Release SIF is built and published by release CI.** `ci.yml` now has a
  tag-only `sif` job that installs rootless `buildah`/`apptainer`, builds the
  bootstrap `appspec`, runs `appspec build --force appspec.appspec` and
  smoke-tests `appspec-<version>.sif`. It uploads the SIF and its `.sha256`
  as the `appspec-sif` artifact; the `release` job verifies them, includes the
  checksum in `SHA256SUMS`, and attaches `*.sif` to the GitHub Release. The
  manual `.github/workflows/appspec-sif.yml` workflow remains for ad-hoc
  builds.

### Fixed

- **`.deb` and `.rpm` packages are now reliably published with releases.**
  Packaging was moved out of an inline x86_64 condition in `build-musl` into
  a dedicated `packages` job in `ci.yml`. It downloads the static x86_64 musl
  binaries from `build-musl`, builds and smoke-tests the Debian package in
  `debian:bookworm` and the CentOS 7 package in `centos:7`, and uploads
  `appspec-packages-x86_64`. The `release` job now depends on `packages` and
  `sif`, requires the `.deb`, `.rpm`, SIF and their `.sha256` files, puts all
  checksums into `SHA256SUMS`, and attaches `.deb`, `.rpm` and `.sif` to the
  release.

## [0.6.52] - 2027-01-01

### Changed

- **`.deb` and `.rpm` packages are built in release CI and published with
  releases.** The x86_64 `build-musl` job in `ci.yml` now builds and
  smoke-tests the Debian and CentOS 7 packages right after the static musl
  binaries and uploads them as `appspec-packages-x86_64`; the `release` job
  validates their presence, adds their `.sha256` files to the combined
  `SHA256SUMS`, and attaches `.deb`/`.rpm` to the GitHub Release alongside the
  tarballs. The manual `.github/workflows/appspec-packages.yml` workflow
  remains for ad-hoc builds.

### Fixed

- **Release SIF build failed on proc-macro crates.** The release SIF
  Dockerfile template (`templates/Dockerfile.appspec.j2`) set global
  `RUSTFLAGS` with `+crt-static` and `relocation-model=static`. Cargo passed
  them to proc-macro crates such as `clap_derive`, which then failed with
  `cannot produce proc-macro ... target x86_64-unknown-linux-musl does not
  support these crate types`. The template now sets target-specific
  `CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS` and builds with
  `--target x86_64-unknown-linux-musl` (the same scheme as the musl release
  CI), so static flags apply only to target artifacts and proc-macros build
  for the host.

## [0.6.51] - 2027-01-01

### Added

- **Manual CI for `.deb` and `.rpm` release packages.** New separate
  workflow `.github/workflows/appspec-packages.yml` (`workflow_dispatch`,
  optional `ref`/`version` inputs) builds the static musl `appspec` and
  `appspec-mcp` binaries in Alpine, then creates
  `appspec_<version>_amd64.deb` inside `debian:bookworm` (with docs,
  copyright and bash/zsh/fish completions) and
  `appspec-<version>-1.el7.x86_64.rpm` inside `centos:7`
  (with `rpm-build`, vault repos and docs), smoke-tests both packages and
  uploads them as the `appspec-packages-<version>` artifact together with
  `.sha256` files and a combined `SHA256SUMS-<version>.txt`. Packaging
  scripts `scripts/package-deb.sh` and `scripts/package-rpm.sh` can also be
  run locally. The workflow does not affect the stable `ci.yml` release
  pipeline.

### Fixed

- **`appspec-sif` workflow Apptainer installation on Ubuntu 24.04.**
  `apptainer` is not available in the Ubuntu archive (`Unable to locate
  package apptainer`). The workflow now installs `software-properties-common`
  and Apptainer from the official `ppa:apptainer/ppa` after installing
  buildah and rootless dependencies, then configures rootless Apptainer as
  before.

## [0.6.50] - 2027-01-01

### Changed

- **Documentation and README audit.** README/README_ru were updated for the
  current feature set (storefront and `appspec://CID` Start/Install scheme,
  `appspec site` workflows, embedded IPFS/IPNS backend and gateway fallback,
  repository federation, `search`/`install`, MCP, and the manual release SIF
  workflow). License sections were moved to the very end of both READMEs.
  `docs/repo.md`, `docs/repo-config.md`, `docs/spec.md`, `docs/roadmap.md`
  and `openspec/project.md` were synchronized with the current CLI/features
  and version `0.6.50`.

## [0.6.49] - 2026-12-30

### Added

- **Manual CI for the release `appspec-<version>.sif` artifact.** New
  separate workflow `.github/workflows/appspec-sif.yml`
  (`workflow_dispatch`, optional `ref`/`version` inputs) bootstraps a host
  `appspec`, installs rootless `buildah` + `apptainer`, then runs
  `appspec build appspec.appspec` with `APPSPEC_ENGINE=buildah` and
  `BUILDAH_ISOLATION=chroot`. The spec
  (`appspec.appspec` + `templates/Dockerfile.appspec.j2`) compiles a static
  musl `appspec` inside `rust:alpine`, packages it into a scratch SIF, checks
  labels/startup via `apptainer`, and uploads
  `dist/appspec-<version>.sif` with sha256. The workflow is independent of
  `ci.yml` and does not affect the stable release pipeline.

### Fixed

- **Scheme links carry only CID and action.** Storefront Start/Install links
  no longer embed the site's repository or gateway settings:
  `appspec://<cid>` and `appspec://<cid>?=install`. The client resolves the
  package/CID with **its own** settings: local repository cache, configured
  `repos.toml`/`APPSPEC_REPO` repository sources (including IPFS/IPNS/HTTP),
  local IPFS backend and `APPSPEC_IPNS_GATEWAY`/`APPSPEC_IPFS_GATEWAY`.
  Extra legacy query parameters are ignored.
- **Install by CID with client settings and clear setup diagnostics.**
  `appspec://<cid>?=install` first looks for the CID in the local repository
  and configured repository sources (pulls/installs the matching version),
  otherwise downloads the SIF by CID through the client's IPFS
  backend/gateways, installs and launches it. If no local IPFS and no
  configured gateways are available and no configured source contains the
  CID, the error explains that the package cannot be found by CID and lists
  the settings to configure.
- **Clear diagnostics when repository sources are unreachable.** If a remote
  source fails to resolve/read (e.g. IPNS resolution or gateway error), the
  command now reports the underlying source error instead of a misleading
  “package not found”.
- **CID Start/Install fetch through client gateways.** `appspec://<cid>` now
  tries `ipfs cat` and then the client's ordered HTTP gateways, so
  Start/Install-by-CID work even when the local IPFS CLI is unavailable.

### Changed

- **Separate scheduled/manual storefront workflow.** The scheduled storefront
  refresh was removed from `ci.yml` (no more 2-hour `schedule` run) and moved
  to `.github/workflows/pages.yml`, which runs every 6 hours
  (`cron: '17 */6 * * *'`) and supports manual `workflow_dispatch` with
  `site_source`, `ipns_gateway` and `runtime_proxy` inputs. It builds
  `appspec` from source, generates the storefront, refuses fixture data and
  deploys GitHub Pages. `ci.yml` keeps PR `pages-check` and push
  `pages-build`/`pages` deployment.

## [0.6.48] - 2026-12-27

### Added

- **Start and Install actions for package versions on the storefront.**
  Package cards, package pages and every row of the version history (including
  previous versions, formerly labelled “Older versions” / «Старые версии»)
  now expose «Старт» (`appspec://<cid>`) and «Установить»
  (`appspec://<cid>?=install`). The runtime refreshes both links for cards,
  the current package page and version rows; a version page stays bound to
  its own version instead of being overwritten with the latest facts.
- **`appspec://<cid>?=install` scheme action.** `appspec run appspec://…`
  accepts `?=install` / `?action=install` / `?install`: it pulls the package
  from the repository (`repo`, `name`, `version` query parameters embedded by
  network storefronts; only `http(s)://`, `ipns://`, `ipfs://` are accepted),
  verifies and installs it into the user scope, then launches the installed
  launcher. Without repository parameters it fetches the SIF by CID,
  recovers the spec from SIF labels, installs and launches it. Plain
  `appspec://<cid>` keeps the direct “Start” behaviour.
- **Ordered IPFS/IPNS gateway list for `appspec site`.** The existing
  `[source].ipns_gateway` / `--ipns-gateway` (alias `--gateway`) list is now
  strictly ordered: the first entry has priority, so a local gateway is
  simply placed first, e.g.
  `ipns_gateway = "http://127.0.0.1:8080,https://ipfs.io,https://dweb.link"`.
  Entries are validated and deduplicated preserving order; the same order is
  used for build and runtime sources. At runtime on an HTTPS page a plain
  HTTP gateway is still subject to mixed-content filtering unless
  `[runtime] proxy` / HTTPS gateway is used.
- **`ipfs://<cid>` source for storefront.** `site.toml`
  (`[source] kind = "ipfs"`, `ipfs = "..."`), `--source ipfs://<cid>` and
  `site init` now accept raw IPFS CID sources, resolved through the same
  gateway list (`<gateway>/ipfs/<cid>/index.json`, fallback `<gateway>/ipfs/<cid>`).
  `gateway`/`gateways`/`ipfs_gateway` are accepted as aliases for
  `ipns_gateway`.

### Fixed

- **Rate-limited gateway URLs now fall back and retry.** An HTTP source URL
  of the form `https://<gw>/ipns/<name>` / `https://<gw>/ipfs/<cid>` (for
  example `https://ipfs.filebase.io/ipns/…`) now appends the configured
  ordered gateway list (default `https://ipfs.io`) as fallback sources and
  runtime sources instead of being stuck with a single rate-limited host.
  The site HTTP client retries 429/5xx/network failures with a short
  `Retry-After` or exponential backoff (long `Retry-After` fails fast to the
  next gateway). `APPSPEC_IPNS_GATEWAY` is now actually read by the
  `appspec site` CLI (`--ipns-gateway`/`--gateway` still take precedence),
  and deploy jobs pass `ipns_gateway` for HTTP gateway URLs too.
- **Pages deploy no longer fails on false drift from remote sources.**
  `pages-build`/`pages-refresh` run `site check` only for local/fixture
  sources; remote sources are built once, avoiding doubled gateway traffic
  and transient `429` drift between build and check.
- **Gateway fallback on missing or invalid responses.** Site build tries the
  next gateway in list order when a gateway is unreachable, returns 404/5xx,
  or returns an invalid body: index responses are validated (UTF-8, JSON,
  signature), `meta.json` is parsed before accepting, optional
  `spec.appspec`/`manifest.json` and catalog TOML/JSON files are validated,
  and 404 for optional files is treated as missing only when all gateways
  returned 404/absent. Runtime `loadIndex` now validates JSON/model per
  gateway and continues to the next source instead of stopping on the first
  HTTP 200 with browser/gateway error HTML.

## [0.6.47] - 2026-12-26

### Added

- **New built-in build templates.**
  - `template = "full-xz"` — `full` rootfs (scratch copy без magicpak) с
    распаковкой tar через `tar -xf` (автоопределение gzip/xz/bzip2; для
    `.tar.xz` нужен `xz-utils` в `build.tools`), подходит для крупных
    архивов вроде браузерных сборок.
  - `template = "appimage-light"` (алиас `appimage-slim`) — компактный
    AppImage-шаблон: main `ldd` + адресный добор dlopen-зависимостей
    браузеров (`libxul`, `libmozsandbox`, `libmozgtk`, `ladybird`,
    `ladybird-gpu`) вместо полного прохода по всем `.so`, без Qt5/libpython/
    openshot-специфичных добавок. Уменьшает размер SIF для AppImage-браузеров
    (ladybird, librewolf и т.п.).

### Changed

- **`appimage` template:** при сборе зависимостей `LD_LIBRARY_PATH` больше не
  включает `/bundle/lib` — встроенный libc из sharun/AppImage ломал системные
  утилиты (`awk`, `du`) с `GLIBC_PRIVATE`; RPATH целевого ELF сам находит
  bundled-библиотеки.

## [0.6.46] - 2026-12-20

### Added

- **Federated repository sources.** `repo ls`, `search`, `show` and `verify`
  accept repeatable `--repo`/`--root` flags and profiles may define
  `[[repos.sources]]` alongside `source`. Indexes are merged: identical
  versions are deduplicated with per-version `sources`, conflicting
  `name:version-release` entries keep the first source and emit a warning
  (or fail with `--strict`), and JSON output exposes `sources`/`conflicts`.
  `show` reads `--spec`/`--sif` from the selected origin; `verify` checks
  every source; `--trace` prints source/conflict diagnostics.
- **Directory CID support for IPFS/IPNS repositories.** `repo ls`/`search`/
  `show`/`verify` and `repo pull --from ipfs://|ipns://` accept a directory
  CID (`<cid>/index.json`) as well as a raw index CID. `repo show` reads real
  `packages/<pkg>/<ver>/meta.json` and `spec.appspec` from the published tree
  and can fetch `--sif` from `blobs/sha256/...` without `ipfs_cid`, including
  IPNS names pointing at a directory CID (with `/ipns/<name>/<path>` gateway
  fallback). Missing tree files fall back to synthesized index metadata and
  SIF-label/bundle spec extraction as before.
- **Embedded offline IPFS backend.** New `IpfsBackend` abstraction with
  `ExternalBackend` (kubo CLI) and `EmbeddedStore`; `[ipfs] backend =
  "external" | "embedded"` and `store` (also `APPSPEC_IPFS_BACKEND`/
  `APPSPEC_IPFS_STORE`). The embedded store supports CIDv1 raw/dag-pb
  (UnixFS, sha2-256), pin/gc, CARv1 export/import and ed25519 IPNS
  keygen/publish/resolve via signed local records, so `repo pin`,
  `publish --ipns --pin-all`, `pull --from ipns://|ipfs://`, `resolve` and
  read commands work without `kubo`. New `repo ipfs id|gc|keygen|export-car|
  import-car` commands (and `resolve --config`/`--root` backend selection);
  CAR import provides external → embedded migration.
- **Read-only HTTP gateway for embedded IPFS.** `repo ipfs gateway` serves
  `/ipfs/<cid>`, `/ipns/<name>` (`/index.json`) and
  `/api/v0/name/resolve?arg=<name>` from the embedded store. TCP binds are
  restricted to loopback (`127.0.0.1`, `::1`, `localhost`); public addresses
  are rejected, and `--unix PATH` binds a `0600` Unix socket. Clients can use
  it through `APPSPEC_IPNS_GATEWAY` without local kubo.
- **Opt-in HTTP peers for embedded IPFS.** `[ipfs] network = "http"` plus a
  non-empty `peers` allowlist (or `APPSPEC_IPFS_NETWORK`/`APPSPEC_IPFS_PEERS`)
  lets the embedded backend fetch missing blocks from allowlisted HTTP(S)
  peers (`/ipfs/<cid>`, sha256 verified against the requested CID and cached
  locally) and resolve unknown IPNS names via `/api/v0/name/resolve`. The
  default remains offline; `network = "http"` without `peers` and `peers`
  without `network = "http"` are rejected by config validation.
- **Yggdrasil/Mycelium overlay URLs for repo transport.** `ygg://[ipv6]:port`,
  `yggdrasil://` and `mycelium://` origins are accepted by `--from`, `--repo`,
  `repo push --to`, profiles `source.url` and `$APPSPEC_REPO`, normalized to
  HTTP over IPv6; `repo serve --listen ygg://[addr]:port` /
  `mycelium://...` binds overlay IPv6. Bracketed IPv6 hosts are supported in
  repo/site HTTP clients. `onion://` and `i2p://` return explicit proxy-
  required errors (proxy support remains future work).
- **IPNS publication lifetime and embedded warning.** `repo publish --ipns`
  now calls `ipfs name publish --lifetime` with a default `8760h` (1 year,
  configurable via `[ipfs].ipns_lifetime` or `APPSPEC_IPNS_LIFETIME`), so
  gateway resolution doesn't expire after the short kubo default when the
  publisher is offline. Publishing with the embedded backend now emits an
  explicit warning that its IPNS record is local-only (no DHT) and cannot be
  resolved by public gateways.
- **Client-side seeding of content fetched from IPFS via local kubo.**
  New client setting `share = "on"|true|"off"|false|"ask"` (default `off`)
  in `repos.toml`, env `APPSPEC_IPFS_SHARE=on|off|true|false|ask` and CLI
  overrides `--share-ipfs`/`--no-share-ipfs` on `repo pull`, `appspec run`
  and `appspec install` (priority CLI → env → client config → off; `ask`
  prompts on a TTY). This is strictly client-side distribution: it never
  writes to the repository or changes `index.json`/`meta.json` — publishing
  to a repository remains admin-only (`repo add/publish`, token push).
  With share on, read commands (`ls`/`search`/`show`/`verify`) pin and
  announce received index/directory/metadata blocks (and blobs fetched by
  `show --sif/--spec`); `pull`/`run`/`install` seed the source
  index/directory root CID plus SIF/bundle/manifest artifacts and bundle
  repo dependencies. Objects are pinned in local kubo (`ipfs pin add` /
  `ipfs add --pin`) with CID verification against `meta.json` and
  announced via `ipfs routing provide <cid>`; nothing is announced if an
  artifact CID mismatches. New manual `appspec repo share PKG:VER` command
  seeds an already-cached client package (not a repository publication).
  Embedded backend pins locally and emits a warning that DHT provider
  announce is unavailable. Pure-Rust P2P node (libp2p/Bitswap/Kademlia/
  standard IPNS) is split into the backlog OpenSpec change
  `add-ipfs-p2p-node` (`proposal.md`, `design.md`, `tasks.md`).

## [0.6.45] - 2026-12-19

### Changed

- **IPNS resolution cache, timeouts and HTTP gateway fallback.**
  `name_resolve` now caches resolved CIDs (`APPSPEC_IPNS_CACHE_TTL`, default
  60s; negative cache `APPSPEC_IPNS_NEGATIVE_TTL`, default 10s), respects
  `APPSPEC_IPNS_TIMEOUT` (default 30s), and falls back to
  `APPSPEC_IPNS_GATEWAY`/`APPSPEC_IPFS_GATEWAY` gateways for
  `/api/v0/name/resolve` and `/ipfs`/`/ipns` content. `repo ls/search/show/
  verify`, `repo pull --from ipns://` and `ipfs://` can now work without a
  local `ipfs` binary when gateways are configured. `repo resolve` gained
  `--trace` showing cache/local/gateway attempts and `--timeout-secs` now
  defaults to `APPSPEC_IPNS_TIMEOUT`.

## [0.6.44] - 2026-12-19

### Added

- **`repo show` over `ipns://` / `ipfs://`.** Reads the index and synthesizes
  metadata (package summary/license/vendor + version facts). `--sif` fetches
  the SIF by `ipfs_cid` (with sha256 verification), `--spec` extracts the
  spec from SIF labels for SIF packages or reads the bundle blob for bundles.
  No `ipfs_cid` only blocks `--sif`/`--spec`, not `--json`/plain show.

### Changed

- **IPFS/IPNS tasks consolidated** into a single `IPFS / IPNS` section in
  `docs/roadmap.md` (repo/IPNS transport, embedded IPFS, gateway fallback,
  legacy `source.ipfs` removal).

## [0.6.43] - 2026-12-19

### Added

- **Installed status in `appspec search`.** New `--installed` flag filters
  repository search results to packages installed in user (`$XDG_DATA_HOME/
  appspec/installed`) or global (`/var/lib/appspec/installed`) scope, and
  `--show-installed` annotates normal results with both scopes, version,
  kind and launcher. JSON output includes an `installed` array when either
  flag is used. Legacy `<state>/manifest.json` installs are recognized too.
  MCP `repo_search` exposes the same `installed`/`show_installed` options.
- **Background bundle launch (`persist = true`).** Generated bundle launchers
  no longer install an EXIT cleanup trap or wait for the base instance when
  the base spec has `persist = true`, so the command returns while the bundle
  keeps running. `appspec stop <bundle.appspec>` now stops all instances with
  the bundle name prefix (previously it rejected bundles).
- **Arguments after `--` for `appspec run`.** `appspec run <spec-or-package>
  -- <args…>` forwards arguments to the executed application: CLI-mode
  `runtime.command`, instance-mode `runtime.entry` via `sh -s -- "$@"`,
  installed launchers, and bundle base `entry` through the generated
  launcher. `appspec run ./appspec-cli.appspec -- --version` and
  `appspec run appspec-cli -- ps` now work.

## [0.6.42] - 2026-12-18

### Added

- **`appspec-mcp` release artifacts.** The release build now packages and
  publishes `appspec-mcp-<version>-linux-<arch>.tar.gz` (with `README.md` and
  `config.example.toml`) alongside `appspec-<version>-linux-<arch>.tar.gz`
  for `x86_64`, `aarch64` and `riscv64` glibc targets. Packaging is shared
  through `scripts/package-release.sh`.
- **Static musl builds based on Alpine.** A new `build-musl` job compiles
  `appspec` and `appspec-mcp` inside `rust:alpine` for
  `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`, verifies the
  binaries are statically linked and runnable, and publishes
  `appspec-<version>-linux-musl-<arch>.tar.gz` and
  `appspec-mcp-<version>-linux-musl-<arch>.tar.gz`. The `release` job now
  waits for both glibc and musl builds.

## [0.6.41] - 2026-12-17

### Fixed

- **Fixture data can no longer reach GitHub Pages.** `pages-build` trims
  `APPSPEC_SITE_SOURCE`, treats any `tests/fixtures/...` source as
  non-deployable, and refuses to upload when the generated
  `data/catalog.json` still contains the fixture repository marker. A stale
  `.github/workflows/pages.yml` on a remote is now replaced by a disabled
  placeholder, so only `ci.yml` (`pages-check`/`pages-build`/`pages`) can
  deploy.
- **New packages appear in the runtime catalog.** The runtime now reconciles
  the “New” and “Updated” grids on the home page, `/new/`, `/updated/` and
  the full `/search/` grid, not only the search page. Packages added to
  `index.json` after the SSG build get a card without a reload; the card
  icon is loaded from the gateway, and the title falls back to
  `/search/?q=<name>` until the next build creates `/p/<name>/`.
  `img-src` now includes the configured gateway origins. Paginated
  `/page/<n>/` keeps its static featured/rank order and is refreshed by the
  next build.
- **No mixed-content requests from HTTPS Pages.** When `--base-url` is
  `https://…`, plain-HTTP IPNS gateways remain available to the build-time
  HTTP client but are removed from runtime sources and CSP. The runtime also
  drops `http://` sources itself when the page is opened over HTTPS, so a
  stale build cannot trigger blocked requests. Set
  `[runtime] proxy`/`--runtime-proxy`/`APPSPEC_IPNS_PROXY` to an HTTPS proxy
  template with `{url}` to keep using HTTP gateways from the browser; the
  runtime sends HTTP URLs through that proxy and CSP allows only its origin.
  Without an HTTPS gateway or proxy the runtime falls back to the static
  `data/catalog.json` snapshot.
- **Scheduled storefront refresh.** A new `pages-refresh` job runs every two
  hours (`schedule`) and rebuilds/deploys the static site from the configured
  HTTP/IPNS gateways on the server, where mixed content does not apply. This
  keeps new packages and package pages up to date for setups that cannot use
  HTTPS gateways or a proxy; `workflow_dispatch` still allows an immediate
  rebuild.
- **Runtime refresh keeps icons and updates package pages.** Existing cards
  no longer lose their SSG icon when the live index has no `icon_filename`;
  the home “All” preview updates existing cards in place without reordering.
  An updated package page now refreshes its version badge, summary, facts
  (`sha256`, `built`, `generator`, `requires`/`provides`), Start/IPFS links
  and version history (creating/reusing the collapsible older-versions
  section).

## [0.6.40] - 2026-12-14

### Fixed

- **RSS/Atom subscription is now visible on the site.** In addition to the
  `<link rel="alternate">` tags, every page header shows a single localized
  subscription icon (`.feed-link`) pointing to the per-locale RSS feed;
  Atom remains available via `<link rel="alternate">`.
- **Clear error for browser-only `*.ipns.inbrowser.link`.** A 403/429 from
  this service-worker gateway now explains that it cannot serve HTTP clients
  and points to a raw IPNS gateway.
- **HTTP redirects and clean gateway errors.** The site HTTP client follows
  301/302/303/307/308 redirects (e.g. Filebase `http://` → `https://`),
  detects redirect loops, and summarizes HTML error pages (`<title>` or
  stripped text) instead of dumping raw markup.
- **429/5xx on optional package files no longer aborts the storefront.**
  Per-package `spec.appspec`, `manifest.json`, icons and screenshots are
  treated as optional: the build continues with a warning and a fallback,
  while `index.json` remains authoritative and `meta.json` only enriches.
- **Storefront icons are back on GitHub Pages.** `pages-build` passes
  `--thesvg` to both `site build` and `site check`, so packages without a
  repository icon get their brand SVG instead of a monogram. The theSVG
  cache is persisted with `actions/cache`, and `site check` uses the same
  icon flags to avoid false drift.
- **Icons are fetched once per build.** `collect` keeps the downloaded bytes
  (not serialized into `data/catalog.json`) and the renderer reuses them,
  falling back to the newest version that still has an icon. This avoids a
  second request per package on rate-limited IPFS gateways.
- **Built-in icons for projects missing from theSVG.** The storefront now
  embeds icons for `openshot`, `virt-manager`, `ghidra`, `fluffychat`,
  `mages`, `strawberry` and `yggstack` (`assets/package-icons/`), with
  source/license attribution in `assets/icons/ATTRIBUTION.txt`. Resolution
  order is repository icon → built-in icon → theSVG → monogram.
- **Pages never deploys test data.** `pages-build` only uploads/deploys when
  `APPSPEC_SITE_SOURCE` points to working data; with an empty or fixture
  source it still runs build+check but skips `upload-pages-artifact` and the
  `pages` job. A new `pages-check` job validates the fixture on pull
  requests without deploying. `pages-build` uses a per-ref concurrency group
  with `cancel-in-progress: true`, so a newer push cancels an older build
  before it can publish.

### Changed

- **IPNS gateway fallback.** `--ipns-gateway` / `APPSPEC_IPNS_GATEWAY`
  accepts a comma-separated list. The site builder tries gateways in order,
  falls through on 429/5xx/timeout/404, and reports all gateway errors if
  none succeeds. The browser runtime also tries all configured sources, and
  CSP `connect-src` includes every gateway origin.
- **GitHub Pages CI no longer rebuilds appspec.** The separate
  `pages.yml` workflow was removed; `pages-build` in `ci.yml` reuses the
  x86_64 `appspec` artifact built by the existing `build` matrix job and
  runs `appspec site build/check` with that binary.
  - `pages-build` extracts `appspec-x86_64` from the build artifact;
  - `pages-build` declares `environment: github-pages`, so an
    environment-scoped `APPSPEC_SITE_SOURCE` is visible to `${{ vars.* }}`;
  - uses `--source "$SRC"` (path, `http(s)://`, `ipns://`) instead of
    `--root`, so the source comes from `APPSPEC_SITE_SOURCE` rather than the
    fixture fallback;
  - `APPSPEC_IPNS_GATEWAY` is passed as `--ipns-gateway`; a browser-only
    `*.ipns.inbrowser.link` source is converted to `ipns://` only when that
    gateway is configured, otherwise the job fails with an actionable error;
  - `pages` deploys the resulting `_site` via `actions/deploy-pages@v4`.

## [0.6.39] - 2026-12-14

### Added

- **`appspec://CID` support.** `appspec run appspec://<cid>` fetches the SIF
  via IPFS (`ipfs cat`), restores the spec from SIF labels and runs it from
  the URI cache. `appspec scheme install|uninstall|status` registers a
  `x-scheme-handler/appspec` desktop handler; the generated site’s “Start”
  button now has a working target.
- **RSS 2.0 and Atom feeds** for the storefront:
  - `/feed.xml`, `/atom.xml` and `/<lang>/feed.xml`, `/atom.xml`;
  - `rel="alternate"` links in `<head>`;
  - `--no-feeds` / `[site] feeds = false` to disable.
- **GitHub Pages deployment** for the storefront (`actions/configure-pages`,
  `upload-pages-artifact`, `deploy-pages`), generating `appspec site` from
  `vars.APPSPEC_SITE_SOURCE` (default fixture).

### Changed

- `appspec site init` writes `feeds = true` into `site.toml`.
- Storefront docs describe feeds and URI handler installation.

## [0.6.38] - 2026-12-12

### Changed

- Maintenance release before the 0.6.39 storefront metadata
  (`appspec://`, feeds, Pages) changes.

## [0.6.37] - 2026-12-12

### Added

- **`appspec-site` merged into the appspec crate.** The storefront engine
  now lives in `src/site/` and is available as:
  - `appspec site init --source …`
  - `appspec site build --config …`
  - `appspec site check --config …`
- Site assets/templates/i18n moved to `assets/`, `templates/site/`,
  `i18n/`; fixture repo and 63 integration tests moved to
  `tests/fixtures/site/` and `tests/site_*.rs`.
- Storefront OpenSpec change/specs merged into `openspec/`.

### Changed

- `pulldown-cmark`, `hex` and `webpki-roots 0.26` added to the main crate
  for site Markdown/HTTPS/signature helpers.
- `appspec site` reuses the same CLI flags as the former `appspec-site`
  binary; no separate binary is required.
- Documentation: `docs/site.md`, README/README_ru, roadmap and OpenSpec
  project/config updated.

## [0.6.36] - 2026-12-12

### Added

- **MCP workspace integration.** `appspec-mcp` moved into the appspec
  repository as the `mcp/` workspace member; its OpenSpec contract moved to
  `openspec/`. Build everything with:
  `cargo build --release --workspace`.
- **`appspec mcp [ARGS]`** — thin wrapper that locates `appspec-mcp` next to
  the `appspec` binary (or in `PATH`, or via `APPSPEC_MCP_BIN`) and forwards
  all arguments. Supports stdio and Streamable HTTP through the MCP binary.
- CI job `test-mcp` for `cargo test -p appspec-mcp`.
- `mcp/scripts/smoke-mcp.sh` now resolves the workspace target dir and
  reports a clear error if `appspec-mcp` is not built (previously it exited
  silently with code 127 when only `target/release` existed).

### Changed

- `cargo test`/`cargo build` at the repo root still use `default-members =
  ["."]`; use `--workspace` or `-p appspec-mcp` for the MCP crate.

## [0.6.35] - 2026-12-10

### Fixed

- **`repo publish --ipns` / `--pin-all` did not pin `index.json`.**
  The index was added with `--pin=false` unless `--pin` was passed, so
  `ipfs repo gc` removed the block referenced by the IPNS record. The
  package blobs were pinned, but the published index disappeared.
  `--ipns` and `--pin-all` now always pin the index file, and a normal
  `publish --ipns` is safe against `ipfs repo gc`.
- Updated the publish/pinning documentation:
  - `--pin-all` is the opt-in way to pin package blobs (since 0.5.2);
  - `--ipns` pins the index itself;
  - added a troubleshooting section for “IPNS resolves but content was
    GC'd”.
- **`repo pin` progress is ordered.** Parallel workers now buffer per-package
  output and flush it as `1, 2, 3, …`, so bundle/manifest sublines stay with
  their package and no longer interleave or jump backwards.

## [0.6.34] - 2026-12-09

### Added

- **`appspec ps --processes`** — additionally show host processes whose
  command line contains `apptainer`/`singularity` (pid, elapsed time,
  command). `ps --json --processes` returns `{ "instances": …,
  "processes": […] }`.
- **`appspec cache ls --sort size|age|name`** and **`--paths`**; the
  default table now shows entry names instead of full paths.
- **Filtered `appspec cache clean`:**
  - `--older-than 30s|15m|12h|7d|2w`;
  - `--name SUBSTRING`;
  - `--min-size 100|10K|500M|2G`.
  Without filters the selected cache roots are removed entirely; with
  filters only matching top-level entries are removed.

### Changed

- Bundle-cache running-instance protection now checks whether the actual
  removal targets live under the bundle cache, so cleaning only `run` or
  `icons` entries is not blocked by running instances.

## [0.6.33] - 2026-12-08

### Added

- **`appspec ps [--json]`** — show running Apptainer instances
  (`apptainer instance list`, JSON via `--json`).
- **`appspec cache ls [--kind run|bundles|icons|all] [--json]`** —
  list cache entries with recursive sizes, modification age and total
  size.
- **`appspec cache clean [--kind ...] [--dry-run] [--force]`** — remove
  run launchers/staging, bundle sandboxes/extensions and downloaded icons.
  - `--dry-run` prints what would be removed;
  - bundle persistent state (`$XDG_DATA_HOME/appspec/bundles`) is never
    touched;
  - cleaning bundles is refused while Apptainer instances are running
    unless `--force` is passed.

## [0.6.32] - 2026-12-08

### Added

- **`appspec run --build` for local specs.** Before launching, appspec
  rebuilds the SIF when it is missing or when the `.appspec`/`Dockerfile`
  is newer than the SIF. This prevents running an Electron app from a
  stale image (the same class of problem as the stale launcher).
  - For bundles the flag is not needed: `bundle build` already refreshes
    stale local SIFs.
  - For repository package names the flag is ignored with a warning.

### Changed

- **`appspec build` rebuilds stale SIFs automatically.** If the SIF exists
  but the spec or generated Dockerfile is newer, `build` rebuilds it
  without requiring `--force`. `--force` still forces a rebuild when
  everything is up to date.
- `appspec run` on a stale SIF now prints a hint to use
  `appspec run --build` (or `appspec build -f`).
- `appspec all` benefits from the same freshness check because it calls
  `build` first.

## [0.6.31] - 2026-12-07

### Added

- **`template = "electron"`** — dedicated minimal runtime for
  Electron/Chromium GUI apps:
  - multi-stage build: the builder unpacks the `.deb` payload into a
    staging tree; the final image installs only the curated Debian runtime
    set (GTK, NSS, GBM, ALSA, XCB, xkbcommon, D-Bus, fonts) plus the
    `.deb` `Depends` and copies just the app/resources;
  - `tar`/`binary` sources and `[build.apt].extra` are supported too;
  - writable `/tmp`, `/var/tmp`, `/dev/shm` (1777), Apptainer startscript,
    `TMPDIR=/tmp` and `ELECTRON_DISABLE_SANDBOX=1` in the final image;
  - no full builder rootfs and no `ldd`-only collection (Electron loads
    NSS/GTK/GBM/ALSA libraries via `dlopen`, which `ldd` misses).
- `examples/opencode-desktop.appspec` and
  `appspec-specs/opencode-desktop.appspec` now use the new template and
  include the Chromium `/dev/shm`/`--disable-dev-shm-usage` fixes.
- VSCodium specs also switched to `template = "electron"`; only
  `/usr/share/codium` is copied, runtime tools come from packages.
- New `docs/electron.md` summarizes the Electron issues collected from the
  “Check abf connection” session: SIGTRAP, dlopen libraries, missing
  resources, `/dev/shm`, Chromium sandbox and D-Bus.

### Fixed

- **Stale `run.NAME.sh` after editing a spec.** `appspec run` previously
  regenerated the launcher only when the file was missing, so an old
  setup/entry (for example without `--disable-dev-shm-usage`) could be
  reused and cause Electron SIGTRAP. `run` now re-renders generated files
  on every invocation and writes them only when their content changed,
  keeping mtimes stable for unchanged specs. Heredoc tags in the launcher
  are now deterministic (previously a timestamp made every render look
  different).
- Documented Electron SIGTRAP, D-Bus noise and launcher-staleness causes
  in `docs/troubleshooting.md`.

## [0.6.30] - 2026-12-07

### Added

- **Unified `appspec build` for packages and bundles.** The spec kind is
  detected from `[package]` / `[bundle]`, so the same command now builds a
  SIF or a bundle launcher. Bundle options moved to the top-level command:
  `--output`, `--no-build`, `--no-lock`, `--locked`, `--repo`,
  `--trusted-key`, `--allow-unsigned`.
  - `appspec build --force` keeps the package meaning ("rebuild SIF"); for
    bundles the launcher is regenerated anyway.
  - Bundle-only flags on a `[package]` spec are rejected with a clear error.
  - `appspec bundle build` remains as a deprecated-compatible alias.
  - `appspec all`/`appspec gen` continue to auto-detect the spec kind.

## [0.6.29] - 2026-12-07

### Added

- **Fallback icons from [theSVG](https://thesvg.org).** When
  `[install].icon` is absent or the local file is missing, appspec looks up
  the package/`bin` name in theSVG (with a jsDelivr CDN fallback) and uses
  the SVG both for SIF icon labels at build time and for the installed
  `.desktop` icon. Lookup failures are non-fatal.
  - `[install] icon_fallback = false` or `APPSPEC_NO_ICON_FALLBACK=1`
    disables the lookup.
  - `APPSPEC_ICON_BASE_URL=<dir>` points at an offline mirror with the
    same `<base>/<slug>/default.svg` layout (also accepts `file://`).
  - Downloaded icons are cached in `$XDG_CACHE_HOME/appspec/icons/`.

## [0.6.28] - 2026-12-06

### Added

- **Top-level `appspec search [QUERY]`** (also filters `--license`,
  `--arch`, `--vendor`, `--requires`, `--spec-sha256`, `--json`, `--limit`).
  `repo search` stays as a deprecated alias.
- **Package-aware search queries:**
  - `demo` → exact package name (falls back to free-text name/summary
    substring when no such package exists);
  - `demo:11` → all `11.x` versions;
  - `demo:11.0` → all releases of version `11.0` (prefix if no exact);
  - `demo:11.0-1` → exact version-release key.

## [0.6.27] - 2026-12-06

### Fixed

- **Auto-pull now works when `$APPSPEC_REPO` is set to a remote URL or
  profile.** 0.6.26 skipped auto-pull whenever the env var existed, which
  is the normal client setup (`APPSPEC_REPO=ipns://…`). Now only an
  explicit `--repo` disables it; a local `$APPSPEC_REPO` path/profile
  naturally yields no remote sources and is a no-op.

## [0.6.26] - 2026-12-06

### Added

- **`bundle build` auto-pulls missing local-spec packages from the default
  client profile.** For each local `spec = "./x.appspec"` whose SIF is not
  built and whose package is absent from the local repo, the package is
  pulled from the profile sources (ipns/url/path) before resolution, then
  the repo SIF is used. Runs only when neither `--repo` nor
  `$APPSPEC_REPO` is set; pull failures are warnings and fall back to the
  local build. This removes the manual `repo pull` before building bundles
  on client machines.

## [0.6.25] - 2026-12-06

### Fixed

- **Bundle commands use the client config, not `repo-server.toml`.** They
  are client-side operations and must work on machines without a server.
  Repository resolution order is now:
  1. `--repo PATH`;
  2. `$APPSPEC_REPO` (path, URL or profile name — URLs fall back to the
     local XDG cache);
  3. local `source.path` of the default client profile (`repos.toml`);
  4. `$XDG_DATA_HOME/appspec/repo` / `~/.local/share/appspec/repo`.
  Remote profiles (url/ipns) are not used directly by `bundle build`; pull
  packages first (`appspec repo pull …` / `appspec run …`), then build.
  The 0.6.24 note about `repo-server.toml` was wrong.

## [0.6.24] - 2026-12-06

### Fixed

- **Bundle prefers an already built repo package over rebuilding a local
  spec.** If a local `spec = "./foo.appspec"` has no SIF yet but the same
  `name:version` exists in the configured repository (including
  `[repo].root` from `repo-server.toml`), the repo SIF is used and a log
  line says so. A local SIF, when present, still wins. This avoids
  Buildah/Docker pulls and full rebuilds of bases/components that are
  already published.
- Bundle commands now resolve the repository through `repo-server.toml`
  (the same `[repo].root` as `repo` subcommands) when neither `--repo` nor
  `$APPSPEC_REPO` is set.

## [0.6.23] - 2026-12-06

### Fixed

- **AppImage template now ships GUI data files.** The scratch SIF was
  copying libraries but not `/etc/fonts` + `/usr/share/fonts`, GLib
  schemas, MIME data, X11 xkb or GIO/gdk-pixbuf modules. Electron apps
  (Joplin, etc.) crashed with `Fontconfig error: Cannot load default config
  file` / SIGTRAP. These directories are now copied from the builder when
  present. Rebuild the affected spec after upgrading.

## [0.6.22] - 2026-12-05

### Added

- **`repo pull --spec-only` works with IPFS and OCI.** The SIF is fetched,
  the original spec is recovered from its labels
  (`org.appspec.spec.content.base64`) via `apptainer inspect`, and only
  `spec.appspec` + `meta.json` are written (no SIF blob). Requires
  `apptainer` in `PATH`/`$APPSPEC_APPTAINER`.

## [0.6.21] - 2026-12-05

### Added

- **Explicit mount mappings** for components:
  ```toml
  [[components.mounts]]
  from = "./data"
  to   = "/data"
  ```
  `from` follows the same host-source rules as string mounts (`PWD`, `HOME`,
  absolute paths); `to` must be absolute. String entries
  (`mounts = ["PWD", "/proc"]`) keep the old “host path → same path”
  behaviour. Mapped mounts are emitted in bridge scripts (sandbox) and in
  base/instance `--bind from:to` arguments.

## [0.6.20] - 2026-12-01

### Added

- **Extension cache GC on `bundle build`.** After resolving the current
  extensions, `cache/extensions/` drops prepared dirs/files that are no
  longer referenced (removed extensions, old versions, `.tmp-extract-*`,
  stale URL/CID `.bin` payloads). The cache is per-bundle, so this is safe;
  `extensions.json` is preserved until the existing reset step.

## [0.6.19] - 2026-11-28

### Added

- **`[[components.files]].overwrite = false`** — the launcher writes the
  file only if the target does not already exist inside the container
  (`if [ ! -e TARGET ]; then ... fi`). Default remains `true`.
  Useful for seed configs that must not clobber user changes.

### Fixed

- **Repeated warning noise.** “no trusted keys configured” and the
  “server config points to …, using defaults” warning now print once per
  process instead of once per index/package/bundle source.
- **Nested bundles are rejected explicitly** with a clear error instead of
  a TOML/`load_spec` failure (`bundle build`, `bundle check`, `repo add`).

## [0.6.18] - 2026-11-28

### Fixed

- **`run`/`install` cache fallback on read-only `$HOME`.** `run_cache_dir`
  probes writability and falls back to `$XDG_RUNTIME_DIR/appspec/run` and
  then `/tmp/appspec-run-<uid>` (final `/tmp/appspec-run`). This fixes
  `Permission denied` on CI runners where `$HOME/.cache` is not writable
  (observed on riscv64), and makes `appspec install <package>` work there.

## [0.6.17] - 2026-11-27

### Added

- **`appspec uninstall <package>`** removes a package installed by name:
  - reads `$XDG_DATA_HOME/appspec/installed/<name>.json` (global:
    `/var/lib/appspec/installed`);
  - bundle: removes the installed launcher;
  - SIF: removes all files from the install manifest (SIF, setup, launcher,
    desktop/icons) and the state dir;
  - falls back to `<bin-dir>/<name>` and
    `$XDG_DATA_HOME/appspec/<name>/manifest.json` for installs made before
    the registry existed.
  Local `.appspec` paths still use the old path-based uninstall.

## [0.6.16] - 2026-11-27

### Changed

- **`appspec run <package>` prefers installed launchers.** New behaviour:
  1. installed package (`~/.local/bin/<name>` or the SIF install manifest)
     → run it directly;
  2. otherwise local index → newest local version;
  3. otherwise/`--refresh` → remote sources.
  `--refresh` bypasses installed launchers and re-resolves from repositories.
  Exact refs (`foo:1.0-1`) and explicit `--from`/`--profile`/`--root` also
  bypass the installed shortcut.
- `appspec install <package>` writes
  `$XDG_DATA_HOME/appspec/installed/<name>.json` with kind, version and
  launcher path (global: `/var/lib/appspec/installed`).

## [0.6.15] - 2026-11-27

### Added

- **`appspec install <package>` from the repository** (no local `.appspec`
  required):
  - resolves the newest version across local cache and configured remote
    sources (`--from`/`--profile`/`$APPSPEC_REPO`) and pulls it if needed;
  - **SIF packages** go through the normal install path: SIF, `setup.sh`,
    launcher, optional desktop/icon (spec is recovered from SIF labels when
    `spec.appspec` is absent);
  - **bundle packages** build their launcher and install it to
    `$XDG_BIN_HOME` (or `~/.local/bin`; `/usr/local/bin` for `--global`).
  - New flags: `--from`, `--profile`, `--root`, `--trusted-key`,
    `--allow-unsigned`. `--custom` requires a local spec.

`appspec uninstall` still accepts a spec path, not a package name.

## [0.6.14] - 2026-11-27

### Changed

- **Single repository lock.** `repo serve` push handlers now take the same
  `<root>/.lock` flock as `repo add`, `repo pin`, `repo sign` and
  `publish-index`. The in-process `write_lock` mutex remains only to
  serialize server threads. This closes the documented race between HTTP
  push and a local `repo add` on the same root.

## [0.6.13] - 2026-11-26

### Fixed

- **VSIX extensions fetched by CID/URL are unzipped even when the cache
  file has no extension** (`<cid>.bin`). `prepare_as_archive` now treats
  `parse_vsix` as "this is a zip" instead of relying on the filename, so
  `tar: Это не похоже на tar-архив` no longer breaks bundle builds.
- Manifest extensions now store `kind` (`vsix`/`file`/`archive`), and
  `run` materializes it as `type = ...`; older manifests fall back to
  inferring the kind from the original `file`/`url`.

## [0.6.12] - 2026-11-26

### Fixed

- **Base entry/runtime recovery when `spec.appspec` is missing.** Packages
  pulled from IPFS have only the SIF blob; `resolve_repo_source` now falls
  back to `apptainer inspect --labels` and decodes
  `org.appspec.spec.content.base64`. This restores `[runtime].setup` →
  `[bundle.base].entry` (and inherited runtime binds/home), fixing
  `не удалось определить entry для base` for IPNS-pulled bundles.

## [0.6.11] - 2026-11-26

### Fixed

- **`appspec run <package>` chooses the newest version across local and
  remote indexes.** Previously a cached local index won unconditionally:
  `run vscodium-dev` kept using `0.1.0-1` even when IPNS advertised
  `0.1.1-1`, so it never pulled the fixed bundle (inlined wrapper, new
  manifest). Now all configured remote sources are queried and the maximum
  `sort_key` wins. Exact refs still resolve to the same key.

## [0.6.10] - 2026-11-26

### Fixed

- **Macros in bundle specs are expanded** (`%{_bindir}`, `%{_sbindir}`,
  `%{_libdir}`, `%{name}`, `%{version}`, custom `[macros]`). Previously
  `bundle build`/`check` saw literal `%{_bindir}/git` and failed
  `binary должен быть абсолютным`.
  `load_bundle` now expands macros before deserializing; bundle publishing
  stores the expanded spec. Builtins `name`/`version` come from
  `[bundle].name`/`.version`; other path builtins use the same defaults as
  specs (`/usr/bin`, `/usr/sbin`, `/usr/lib64`, …).

## [0.6.9] - 2026-11-26

### Fixed

- **IPFS pull keeps packages in the index.** When `spec.appspec` is not
  available from IPFS, `repo pull` no longer deletes `meta.json` along with
  it. The SIF blob is enough for `bundle build`/`run`, and dropping meta
  removed the package from the freshly rebuilt `index.json` (causing
  `... not in repo index` errors for bundles pulled from IPNS).
- **`run <bundle>` rewrites extensions from the manifest.** Published
  bundles may reference a local `.vsix` that was converted to a CID; the
  materialized spec now replaces `file`/`cid`/`url` in `[[extensions]]`
  with the manifest's actual source instead of looking for a missing local
  file.
- **Bundle publish inlines UTF-8 `[[components.files]].from` files** into
  `content` in the stored spec. Self-contained specs no longer need
  adjacent local files such as `libvirtd-wrapper.sh`. Binary files still
  require `content`/URL/CID.

## [0.6.8] - 2026-11-23

### Fixed

- **Auto-published dependency SIFs without labels:** if an existing
  `<name>.sif` has no `org.appspec.*` labels (old/foreign/empty build),
  `repo add bundle.appspec` now rebuilds it with
  `appspec build --force <spec>` and retries the add. Inspect errors include
  the SIF path, so failures identify the exact file.

## [0.6.7] - 2026-11-23

### Added

- **Bundle dependencies are auto-published:** for local `spec = "./x.appspec"`
  references missing from the repo, `repo add bundle.appspec` first
  builds/locates the SIF and adds it, then reindexes and publishes the
  bundle. Existing packages with their blob present are left untouched.
  `--no-deps` disables auto-publishing; `--no-build` still forbids building
  missing SIFs. `--force`/`--pin-ipfs` apply to dependencies too.

## [0.6.6] - 2026-11-23

### Added

- **`appspec repo add package.appspec`** now accepts an app spec:
  1. reads the spec and resolves its SIF (`[runtime].sif_file` or
     `<name>.sif`);
  2. rebuilds it if missing or older than the spec;
  3. adds the resulting SIF exactly like `repo add package.sif`.
  `--no-build` disables rebuilding (missing SIF is an error, stale SIF is
  used with a warning). `--arch`, `--release-suffix`, `--force`,
  `--pin-ipfs` apply to the resulting SIF.
- Mixed arguments work: SIFs, `.appspec` app specs and `[bundle]` specs
  can be passed to one `repo add` (add specs first, then bundles).
- `repo add` classifies inputs by TOML: `[package]` → app spec,
  `[bundle]` → bundle, both → error.


## [0.6.5] - 2026-11-22

### Added

- **OCI export/import for bundle packages:**
  - `repo export-oci` pushes `kind = "bundle"` as an artifact with type
    `application/vnd.appspec.bundle.v1+json`; the blob is an
    `OciBundlePayload` containing the original `spec.appspec` and raw
    `manifest.json`, so their sha256 values stay verifiable;
    annotations include `org.appspec.kind=bundle`, `bundle_sha256`,
    `manifest_sha256`, `arch`, `epoch`.
  - `repo pull --from oci://...` restores bundle spec + manifest, writes
    blobs/meta and recursively pulls base/components through the same OCI
    index. `--spec-only` works for OCI bundles.
- `export-oci --dry-run` prints the bundle push command.
- **Bundle version from TOML:** `repo add` uses `[bundle] version`
  (and optional `release`/`epoch`) when `--version`/`--release`/`--epoch`
  are not passed.
- **Local bundle specs are publishable:** `spec = "./vscodium.appspec"`
  is resolved to the matching repo package by package name + version
  (`vscodium:0.1.0` → canonical `vscodium:0.1.0-N`). If the package is not
  in the repo, the error names it and suggests `appspec repo add`.
- **Local extension files are published as CIDs:** `[[extensions]].file`
  is pinned with `ipfs add --pin` and stored in the manifest as `cid`.
  Without `ipfs`, the error suggests using `cid`/`url`.

### Notes

- Aggregate OCI payload is a single JSON blob (not a multi-layer
  artifact), matching the existing single-blob pull implementation.

## [0.6.4] - 2026-11-22

### Added

- **`repo pin` supports bundle packages:** both the bundle spec blob
  (`bundle_sha256`) and the resolved `manifest.json` blob
  (`manifest_sha256`) are added/pinned to IPFS. The command updates
  `meta.ipfs_cid` and `meta.manifest_ipfs_cid` and reindexes as usual.
  `--dry-run`, `--dht`, batch `pin ls` and timeout handling apply.

### Notes

- OCI export/pull of bundles is still not implemented (export skips
  bundles with a warning, pull gives an explicit error).

## [0.6.3] - 2026-11-22

### Added

- **`repo pull` supports bundle packages** (`kind = "bundle"`) from:
  - local path — copies `spec.appspec`, `manifest.json`, bundle/manifest
    blobs and recursively pulls base/components by canonical repo refs;
  - HTTP — same, fetching `/packages/...` and `/blobs/sha256/...`;
  - IPFS/IPNS — fetches spec and manifest by `ipfs_cid` /
    `manifest_ipfs_cid` and recursively pulls dependencies.
- **`appspec run <bundle-name>`**:
  - resolves the bundle from the local/remote index and pulls it if needed;
  - rewrites base/component sources using the manifest's canonical
    `name:version-release` refs;
  - builds the launcher with the local repo (`bundle build --no-lock`) and
    runs it; `--dry-run` stops after building the launcher.
- Bundle pull also works with `--spec-only` (spec + manifest, no blobs/deps).

### Fixed

- **`repo add <bundle>` idempotency:** `manifest.json` is deterministic
  (no `built_at`/`generator`). Previously the timestamp changed the manifest
  hash, so a second add in a different second failed with a false
  "different sha256" conflict. Provenance remains in `meta.json`/`index.json`.

### Notes

- `repo pin` for bundles (bundle + manifest blobs) and OCI export of
  bundles are still not implemented; `pin` reports bundle entries as
  skipped and `oci export`/`pull` give explicit errors.

## [0.6.2] - 2026-11-21

### Added

- **`repo add <bundle.appspec>`** publishes a bundle as a repository
  package (`kind = "bundle"`). `repo add-bundle` is a visible alias.
  Bundle version is passed with `--version` (`--release` default `1`,
  `--epoch` default `0`).
- Bundle publishing writes:
  - `spec.appspec` — original bundle TOML;
  - `manifest.json` — `BundleManifestV1` with canonical
    `name:version-release` refs and SIF/spec hashes;
  - `meta.json` + index entry with `bundle_sha256`, `manifest_sha256`,
    `manifest_ipfs_cid` and `kind = "bundle"`;
  - blobs for the bundle spec and manifest (so `gc`/IPFS see them).
- Bundle sources must be repo refs (`foo`, `foo:1.0`, `foo:1.0-1`) or
  `cid`; local `spec`/`sif`/`manifest` paths and local extension files
  are rejected with a hint.
- `repo check` verifies bundle/manifest blobs and hashes;
  `repo ls`/`show`/`search` display `kind` and the correct artifact hash;
  `repo gc` keeps bundle + manifest blobs.

### Notes

- `repo pull` of a bundle, `repo pin` of bundles and OCI export of bundles
  currently fail with a clear "not supported yet" message; these are the
  next step (C).

## [0.6.1] - 2026-11-21

### Added

- **Repository schema groundwork for bundles** (A.2 of bundle-as-artifact):
  - `MetaV1.kind` / `IndexVersion.kind` with `sif` (default) and `bundle`;
    old `meta.json`/`index.json` entries without `kind` still parse as `sif`.
  - `bundle_sha256`/`bundle_size`, `manifest_sha256`/`manifest_size` and
    `manifest_ipfs_cid` fields for bundle packages.
  - `BundleManifestV1` (`src/bundle/manifest.rs`): resolved base/components/
    extensions with canonical `name:version-release` refs and hashes.
  - `PackageKind`, `MetaV1::is_bundle()`, `IndexVersion::is_bundle()`,
    `artifact_sha256()` helpers.

`repo add`/`pull`/`index` currently write `kind = "sif"`; publishing and
running bundles are the next steps (B/C).

## [0.6.0] - 2026-11-20

### Added

- **`spec = "..."` is universal in bundle sources** (base and components).
  Resolution is three-tier:
  - **explicit path** (`./foo.appspec`, `/abs/foo.appspec`,
    `sub/foo.appspec`, `~/foo.appspec`): local file only; error if missing.
  - **ambiguous** (`foo.appspec` — no path separator, ends with
    `.appspec`): try local `./foo.appspec` first; if missing, fall back to
    `foo:latest` from the repository.
  - **repo ref** (`foo`, `foo:latest`, `foo:1.0`, `foo:1.0-1`): resolve
    through `index.json` with the same rules as `appspec run <package>`
    (`latest`, max release for version-only, exact key).

### Deprecated

- **`repo = "name[:ver]"`** in `SourceSpec`: alias for
  `spec = "name[:ver]"`. Normalized at `load_bundle` with a warning.
  Removed in 0.7.0.

### Changed

- `resolve_repo_source` / `check_repo_source` accept `latest` and
  version-only refs (`foo:1.0` → max release) via
  `run_package::pick_version`.
- **`bundle.lock.toml` stores canonical repo refs** (`name:version-release`),
  so `foo`, `foo:latest` and `foo:1.0` are locked and drift-checked
  correctly.
- `lock::generate` detects repo sources from `spec` (not only the
  deprecated `repo` field).

### Migration

- Old: `repo = "git:2.47.2-1"` → New: `spec = "git:2.47.2-1"`.
- Local (unchanged): `spec = "./git.appspec"`.
- New: `spec = "git.appspec"` — local if present, otherwise `git:latest`.

## [0.5.5] - 2026-11-19

### Added

- **`[[components]].bins`** — дополнительные бинари компонента. Codegen
  генерирует для них bridge'и в `/opt/appspec/bin` внутри base-instance
  и создаёт symlink'и в `target`
  (`/usr/bin/NAME` → `/usr/local/bin/NAME`, либо `{ name, path, target }`).
  `bins` требует `mode = "chroot"` или `"both"`.

- **Вложенные bridge'и**: каждый bridge перед chroot монтирует
  `/opt/appspec/bin` и mount-пути остальных sandbox-компонентов, а также
  добавляет `/opt/appspec/bin` в PATH. Цепочки вида
  `tofu -> qemu-img -> libvirtd` теперь работают.

- **`bridge = "exec"`** — запуск бинаря компонента из его rootfs без
  chroot, в namespace base. Нужен `tofu`: его `local-exec` должен видеть
  base-tools (`ansible-playbook`, `qemu-img`, `ssh`) и текущий проект,
  а не пустой chroot opentofu-sandbox. Компонент при этом остаётся
  отдельным атомарным sandbox'ом.

### Fixed

- **`vscodium.appspec`: `wget` и `curl` добавлены в `[build.apt].extra`.**
  В `template = "full"` список `tools` не гарантирует наличие этих
  утилит в rootfs, из-за чего в base-instance не было `wget`/`curl`.

- **Bridge для `bins`/`binary` ищет `/usr/bin/NAME` и `/bin/NAME`.** Alpine
  кладёт `bash` в `/bin/bash`, а спецификация `bins = ["bash"]` по
  умолчанию даёт `/usr/bin/bash` — bridge падал с
  `bridge[ansible]: /usr/bin/bash отсутствует`. Теперь путь
  переразрешается в парный каталог, если в sandbox есть только он.
  Ошибка стала показывать реально проверенный путь.

- **VSCodium снова видит подготовленные расширения.** Если в
  `--extensions-dir` оставался пустой `extensions.json` (`[]`) от
  прошлого запуска, VS Code/VSCodium доверял манифесту и не сканировал
  каталоги — GUI показывал «no installed extensions». Launcher теперь
  удаляет `extensions.json` перед стартом редактора, чтобы он
  пересканировал каталог и пересобрал манифест.

- **`APPSPEC_DISABLE_KVM` пробрасывается в base-instance**, а bridge'и
  при `APPSPEC_DISABLE_KVM=1` не монтируют `/dev/kvm` в satellite-chroot.
  Раньше qemu внутри virt-daemon chroot всё равно получал нерабочий
  `/dev/kvm` и падал с `failed to initialize kvm: Inappropriate ioctl
  for device`. Проверка `[ -e /dev/kvm ]` в lesson'ах должна
  дополнительно учитывать `APPSPEC_DISABLE_KVM`.

- **`appspec run` останавливает старые instance'ы этого bundle**
  (`<name>-*`) перед запуском нового. Иначе уже запущенный codium с тем же
  `--user-data-dir` перехватывал новый запуск, и терминалы оставались в
  старом instance со старыми `/opt/utils`.

- **Bridge-скрипты пишутся внутрь base-instance в `/opt/appspec/bin`**
  (снимок на запуск), а не в общий cache. Это убирает ситуацию, когда
  старый instance видит новые bridge'и, но старые `/opt/utils`.

- **`/dev/kvm` больше не превращается в пустой файл.** Bridge для
  device-файлов биндит родительский каталог (`/dev`), а не создаёт
  regular-file заглушку. `/dev/kvm` попадает в base только если на хосте
  это char/block device. Добавлен `APPSPEC_DISABLE_KVM=1` для TCG.

- **Каталог расширений внутри `/config/home` создаётся до старта
  instance.** Иначе bind `$BUNDLE_DIR/extensions:/config/home/.vscodium/extensions`
  мог быть скрыт home-bind'ом, и VSCodium не видел расширения. Launcher
  также печатает список смонтированных расширений.

- **bundle пересобирает SIF, если spec новее SIF.** Раньше
  `resolve_source` собирал только отсутствующий SIF, поэтому изменения в
  `virt-daemon.appspec` (например добавление `cloud-image-utils`) не
  попадали в старый `virt-daemon.sif`, и `bins`-bridge падал с
  `exec: /usr/bin/cloud-localds: not found`. Теперь при
  `spec.mtime > sif.mtime` вызывается `appspec build --force`.

- **bundle home больше не лежит в cache.** `[runtime]` базового спека
  наследуется полностью: `vars`, `state_dirs`, `binds`, `optional_binds`,
  `create_dirs`, `env_passthrough`, `xauthority_auto`, `pulse_auto`.
  Для `vscodium-bundle` home теперь `~/vscodium_config/home`, как у
  одиночного `vscodium.appspec`. Fallback для base'ов без bind на
  `/config/home` — `APPSPEC_BUNDLE_HOME`/XDG data.

- **`appspec clean` больше не удаляет persistent state.** Удаляется только
  cache. Для удаления state — `appspec clean --purge BUNDLE`.

### Changed

- `APPSPEC_BUNDLE_HOME` теперь действительно означает state, а не cache.
  Cache переопределяется через `APPSPEC_BUNDLE_CACHE`.

## [0.5.4] - 2026-11-16

### Added

- **`bundle build --locked`**: strict lock mode. Requires `bundle.lock.toml`;
  any drift in `sif_sha256` (base or components) → hard error (exit != 0).
  Conflicts with `--no-lock`.

- **`[[base]]` in `bundle.lock.toml`**: if base source is `repo:`,
  its `sif_sha256`/`spec_sha256`/`base_digest` are now locked. Previously
  only components were locked; base could drift silently.

- **`pull --to PATH`**: alias for `pull --root PATH` (symmetry with
  `push --to URL`).

### Fixed

- **`bundle {build,check,lock}` with `source = repo`**: `resolve_repo_source`
  read `packages/<name>/<ver>/spec.appspec` hard-coded. Now reads
  `meta.spec_filename` (fallback `spec.appspec`) — supports repositories
  that store specs under different names.

- **`open_repo_root_for` fake stub**: previously constructed
  `RepoRoot::with_default_config("/nonexistent-appspec-repo")` when
  no `repo:` sources. Now returns `Option<RepoRoot>` — explicit
  absence, no fake path that could be accidentally read.

### Changed

- **`bundle build`** (without `--locked`): behavior unchanged — drift
  in lock emits warning and proceeds with fresh index (§9.2).
  `--locked` is opt-in strictness.


### Part B: repo + icons polish

- **`publish --ipns --sign`**; auto-sign when `--pin-all` rebuilt the
  index and `[signing].key` is configured.
- **`publish --ipns`** info summary after `--pin-all` (fresh index).
- **`repo check`** verifies `icon_sha256` (I2 for icons).
- **`appspec install`** tries SIF icon labels even when `[install].icon`
  is absent (repo-pulled packages).
- **`resolve_icon`** explicit hint when `apptainer` missing / SIF unreadable.
- **`pull --to`** alias truly implemented.
- test: `nonexistent_repo_root_yields_directory_not_found`.

## [0.5.3] - 2026-11-15

### Fixed

- **`repo pin --dht` fetches from network for blobs that are actually on
  disk.** `pin_one` for `ipfs_cid = Some` never checked the blob file.
  After `repo add` without `--pin-ipfs` (0.4.8+), `ipfs_cid` is computed
  via `add_file_only_hash` (`--only-hash`, no store). Blob file exists in
  `blobs/sha256/<sha>`; block is not in the IPFS blockstore. `pin_one`
  went `is_local_block → false → SKIP` (or DHT timeout with `--dht`).

  Now: for `ipfs_cid = Some`, blob file exists → `ipfs add --pin <file>`
  (fast local, verifies CID matches `meta.ipfs_cid`). Only if file is
  missing → `is_local_block` / DHT.

- **`repo pin` was slow on large repos** — N × `is_pinned` (5s each).
  Now: single batched `ipfs pin ls --type=recursive` → HashSet; per-package
  check is O(1).

- **`RepoRoot::open` misleading error**: "missing index.json" for a
  non-existent directory (wrong cwd or `--root` typo). Now: "repository
  directory not found" + hints (resolved cwd path, server config `[repo].root`).

### Added

- **`ipfs::list_pinned()`** — one batched `ipfs pin ls --type=recursive`,
  30s timeout, returns `HashSet<String>`.

### Changed

- **`repo pin` summary** — `added` counter now also counts `add --pin`
  for `ipfs_cid = Some` + blob file (previously only `ipfs_cid = None`).


## [0.5.2] - 2026-11-15

### Added

- **Parallel pinning** — `repo pin --jobs N` (default 8). Multiple
  worker threads pop packages from a shared queue and run `ipfs add --pin`
  / `ipfs pin add` concurrently. Wall time drops ~N× for local blobs.

- **Local-only default** — `repo pin` now **skips DHT** by default.
  If `ipfs_cid` is set but block is not local (`ipfs block stat` fails),
  the package is skipped with `SKIP not local (use --dht to fetch)`.
  This avoids hours of DHT walk for blobs the publisher doesn't have.

- **`--dht` opt-in** — `repo pin --dht` attempts DHT fetch for non-local
  blobs. Still bounded (parallel × `--timeout` per blob).

- **Progress with ETA** — `[i/N] name:ver — action (Xs) ETA~Ys` on stderr.

### Fixed

- **`publish --ipns` preflight warning was misleading** — `warning: N
  version(s) with ipfs_cid but not pinned` ran **before** reindex,
  counted blobs about to be pinned, and was **slow** (N × 5s
  `is_pinned`). Removed.

- **`repo pin` summary** — new field `skipped (not local)`.

### Changed

- `repo pin` default = parallel (8), local only, skip DHT.
  For previous behaviour (sequential, DHT for all `ipfs_cid=Some`):
  `repo pin --dht --jobs 1 --timeout 600`.


## [0.5.1] - 2026-11-14

### Fixed

- **`repo publish --ipns` hung on DHT**: auto-pin in 0.5.0 called
  `ipfs pin add` for every blob; for blobs not present locally that
  walks the DHT (hours). Auto-pin is now **opt-in** via `--pin-all`.
  Default `publish --ipns` only publishes the index (seconds).

- **`ipfs::is_pinned` / `pin` / `add_file` had no timeout** — could
  hang forever on `ipfs pin ls` or `ipfs pin add` against a stuck daemon
  or DHT walk. Now: `is_pinned` = 5s, `pin` = 600s, `add_file` = 600s.
  Timeout uses `timeout(1)` binary if available.

- **`repo pin` was silent** — no progress, looked frozen on large repos.
  Now prints `[N/M] name:ver — action` on stderr (elapsed, CID, local/DHT).
  `--quiet` suppresses. `--timeout N` (default 600s) per blob.

- **`publish_index` preflight warning** ("N versions without ipfs_cid"
  etc.) was misleading (ran before reindex, saw stale data) and slow
  (14 × 5s `is_pinned`). Removed. `appspec repo pin --dry-run` shows
  the same picture, faster and without side effects.

### Added

- **`appspec repo pin --dry-run`** now shows `would add+pin (local)`
  vs `would pin (DHT, timeout 600s)` per package, so it's clear which
  blobs are cheap to pin and which require network.

- **`appspec repo publish --pin-all`** — opt-in replacement for the
  0.5.0 auto-pin. Equivalent to `appspec repo pin && appspec repo publish --ipns`.

- **`ipfs::is_local_block`** — `ipfs block stat <cid>` with 5s timeout.
  Used by `repo pin` to pick "local (fast)" vs "DHT (slow)" hint.

### Changed

- **`PublishIndexArgs --no-pin`** is deprecated (no-op). Old scripts
  still work; new code should use `--pin-all` for opt-in pinning or
  omit it for default "publish only".

### Migration

- Old: `publish --ipns` = publish + auto-pin (slow). New: publish only.
  Use `publish --ipns --pin-all` for previous behavior (with progress
  and timeouts).


## [0.5.0] - 2026-11-14

### Added

- **`appspec run <package>[:<version>[-<release>]]`**: run a package
  directly from a repository, using `index.json` as the source of truth.
  Version resolution:
  - `foo` or `foo:latest` — max semver, max release within;
  - `foo:2.2.0` — exact version, **max release** among `2.2.0-N`;
  - `foo:2.2.0-1` — exact version+release.
  Source fallback: local cache → `--from` → `--profile` → `$APPSPEC_REPO`
  → default profile. Flags: `--from`, `--profile`, `--root`,
  `--trusted-key`, `--allow-unsigned`, `--dry-run`.
  Files still work: `appspec run ./foo.appspec`.

- **`repo publish --ipns` auto-pin**: before publishing the index, pins
  every blob in `packages/` (adding `ipfs_cid` if missing via
  `ipfs add --pin`, then `ipfs pin add` for existing CID). After auto-pin
  `index.json` is rebuilt; if it was signed, the signature becomes
  invalid and a warning is printed (rerun `appspec repo sign`).

### Changed

- **`publish --ipns`** default behaviour includes auto-pin. Use
  `--no-pin` for the previous behaviour (index only, no blob pinning).

- **`appspec run`** now accepts a package name (no path separator,
  no `.appspec` suffix) in addition to file paths. File paths must be
  given as `./foo.appspec`, `/abs/foo.appspec`, or `foo.appspec`.

### Internal

- `templates::render_launcher_abs(spec, sif_path)` — renders `run.sh`
  with an absolute SIF path (used by `run <package>`).
- `repo::run_package::{parse_package_ref, pick_version}` — pure helpers.
- `load_spec_from_text` — extracted from `load_spec` for reuse.

## [0.4.9] - 2026-11-14

### Added

- **`appspec repo pin`**: pin all SIF blobs in IPFS and fill missing
  `ipfs_cid` in `meta.json`. For each package:
  - if `ipfs_cid` is set: `ipfs pin add <cid>` (skips already-pinned);
  - if `ipfs_cid` is `None` and blob exists: `ipfs add --pin` (raw CID
    for ≤ 256 KB, dag-pb for larger), writes CID to `meta.json`;
  - then `reindex` to propagate `ipfs_cid` into `index.json`.

  This is the missing piece between `repo add` (local) and a
  fully-published IPFS repository: without pinning, `pull --from ipns://`
  fails because blobs are unreachable from the network.

  Flags: `--dry-run`, `--root` / `--repo`.

- **IPNS/IPFS read commands**: `repo ls`, `repo search`, `repo verify`
  now accept `--root ipns://<name>` and `--root ipfs://<cid>`.
  They resolve the IPNS name (or read the CID directly), `ipfs cat` the
  index, and operate on it in memory. No local repo required.

- **`--repo` alias for `--root`** in `repo {ls, search, show, verify, pin}`.

### Changed

- **`repo show` from `ipns://` / `ipfs://`** now fails with a clear
  message pointing to `pull` / `ls` / `search`. The index is a single
  file, not a directory tree, so per-package `meta.json` / `spec.appspec`
  are not addressable over IPFS.

- **`repo publish --ipns`** now preflights the index and prints warnings
  when:
  - N versions have no `ipfs_cid` → `pull --from ipns://` will fail for
    them (fix: `appspec repo pin`);
  - M versions have `ipfs_cid` but blob is not pinned → not reachable via
    IPFS (fix: `appspec repo pin`);
  - `ipfs` binary missing → cannot verify pinning state.

  This makes the publish → pin → pull workflow explicit.

- **`repo verify`** now uses the same index reader as `ls`/`search`,
  unifying the code path. HTTP, IPFS, IPNS are handled identically; the
  `--pubkey` requirement is the same for all remote origins.

### Internal

- `ipfs::is_pinned(cid)` — checks `ipfs pin ls --type=recursive <cid>`.
- `commands::read_index_text_from(origin)` — single entry point for
  reading `index.json` from any origin (HTTP / IPFS / IPNS / path).


## [0.4.8] - 2026-11-14

### Fixed

- **`appspec repo publish --ipns`** and any `ipfs add` call failed with
  `chunker parameters may not exceed the maximum chunk size of 2096896`.
  Root cause: `ipfs::add_file` passed `--chunker=size-1073741824` (1 GB),
  which IPFS rejects (hard limit ~2 MiB). Removed; default chunker
  (256 KB) is used.

- **`repo add --pin-ipfs` on SIF > 256 KB** was broken: `ipfs add
  --raw-leaves` for large files returns a dag-pb root, whose CID is not
  derivable from sha256. The 0.4.4 invariant "local raw CID == ipfs CID"
  only held for ≤ 256 KB. New strategy:
  - files ≤ 256 KB: local raw CID (matches `ipfs add`);
  - files > 256 KB: `ipfs add --offline --only-hash --cid-version=1
    --raw-leaves` (works without daemon, correct dag-pb CID);
  - no `ipfs` binary + file > 256 KB: `ipfs_cid = null`.

- **`repo reindex --backfill-cid`** no longer rewrites existing dag-pb
  CIDs to raw (raw CID points to a non-existent block). Only fills `null`
  entries, using `ipfs add --only-hash` if `ipfs` is available.

- **`repo check`** I2 (`ipfs_cid ↔ sif_sha256`): dag-pb CIDs now emit a
  warning instead of an error (valid for `ipfs cat`, just not derivable
  from sha256). Only raw CIDs (`bafkrei…`) are strictly checked.

### Added

- **`ipfs::add_file_only_hash`** — computes the CID IPFS would assign
  without storing any blocks (`ipfs add --offline --only-hash`). No
  daemon required.

### Changed

- **`ipfs::add_file`** no longer bails on non-raw CID; caller decides
  whether raw is required based on file size.


## [0.4.7] - 2026-11-13

### Added

- **Icons in SIF (E-icon)**: `[install].icon` is embedded into the SIF
  as base64 labels at build time:
  `org.appspec.icon.filename`, `.mimetype`, `.sha256`, `.size`,
  `.content.base64`. Allows `appspec install` from a repository
  (where the icon file itself is not present on disk).

- **Icon metadata in repo**: `repo add` extracts the icon from SIF
  labels, saves it as `packages/<name>/<ver>/icon.<ext>`, and records
  `icon_sha256`, `icon_mimetype`, `icon_size`, `icon_filename` in
  `meta.json` and `index.json`. `repo pull` (HTTP / path) fetches
  the icon alongside `spec.appspec`.

- **Multi-size icons on install**: `appspec install` resizes PNG/JPEG
  icons to 16/22/24/32/48/64/128/256 px under
  `<icon_dir>/<N>x<N>/apps/<name>.png`. SVG is placed into
  `<icon_dir>/scalable/apps/<name>.svg`. Icon source resolution:
  SIF labels first, then `spec_dir/[install].icon` (backward compat).

- **New dependency**: `image = { version = "0.25", default-features = false,
  features = ["png", "jpeg"] }`.

### Changed

- `[install].icon` in `.appspec` is now treated as a **build-time
  source only**. After `appspec install`, the icon lives in
  `~/.local/share/icons/hicolor/` (or `/usr/share/icons/hicolor/`
  for global scope) and is embedded in the SIF.


## [0.4.6] - 2026-11-12

### Fixed

- **`appspec install`**: `templates/launcher.sh.j2` did not emit
  `[runtime.vars]` before `bind_lines` / `create_dirs`. Installed
  launchers for specs that reference `$CONFIG_DIR`, `$MUSIC_DIR`, etc.
  in `binds` / `create_dirs` failed at runtime with
  `unbound variable` under `set -eu` (regression vs. `appspec run`).

  Fix: `launcher.sh.j2` now renders `runtime.vars` (same loop as
  `run.sh.j2`), then overrides `CONFIG_DIR="$STATE"` so the
  install-scope state directory wins over the spec's `$HOME/...`
  default. Regression tests added to `src/templates.rs`.


## [0.4.5] - 2026-11-13

### Added

- **`bundle {build,check,ls,lock} --repo PATH`**: explicit repository root.
  Default: `$APPSPEC_REPO` → `$XDG_DATA_HOME/appspec/repo`.
- **`bundle {build,check,lock} --trusted-key PATH`** (repeatable): ed25519
  public keys for `index.json` verification. Merged with
  `~/.config/appspec/trusted-keys.toml`.
- **`bundle {build,check,lock} --allow-unsigned`**: explicit opt-out for
  unsigned indices (warning emitted).

### Changed

- **`bundle build` / `bundle check` / `bundle lock`** now verify the
  `index.json` signature when repo sources are used. Fail-closed:
  configured `--trusted-key` + invalid signature → exit != 0.
  Empty trusted keys → warning (behaviour matches `repo pull`).
- **`bundle lock`** uses `--repo`; verifies the index signature before
  writing the lock, so a locked bundle cannot be created from a
  compromised index.
- **`bundle build` with `bundle.lock.toml`** verifies the signature in
  `check_drift` as well. Signature failure in lock check is a warning
  (build proceeds to `resolve_all`, which is fail-closed).

### Not verified in this release

- `scripts/smoke-e2e.sh --full`: requires `apptainer` + `buildah|podman|docker`.
  Not run in the 0.4.5 build environment.

### Migration

- Old CLI invocations without `--repo` keep working: default resolution is
  unchanged (`$APPSPEC_REPO` → XDG).
- Old `repos.toml` and `repo-server.toml` parse without changes.


## [0.4.4] - 2026-11-12

### Added

- **IPFS**: SIF sha256 -> CIDv1 computed locally, no `ipfs` daemon required.
  `repo add` writes `ipfs_cid` to `meta.json` unconditionally
  (was: only with `--pin-ipfs`).
- **IPNS**: mutable repository name. `[ipfs].ipns_key` and `[ipfs].ipns_name`
  in `repo-server.toml`; `repo publish --ipns` publishes index via
  `ipfs name publish`; `repo resolve <ipns_name>` resolves name -> CID.
- **IPNS pull**: `source.ipns` in `repos.toml`; `pull --from ipns://NAME`;
  `pull --profile` with `{ ipns, url }` falls back from IPNS to HTTP.
- **`client init --source-ipns k51...`**: create IPNS-only or IPNS+URL profile.
- **`repo reindex --backfill-cid`**: fill or rewrite `ipfs_cid` for packages
  added before 0.4.4. Rewrites non-raw (legacy dag-pb) CIDs to raw.
- **`sha256_from_cid`**: decode CIDv1/raw back to sha256-hex. Used in
  `repo check` for I2 (`ipfs_cid <-> sif_sha256`).

### Changed

- **`PullOpts.from: Option<String>` -> `PullOpts.sources: Vec<String>`**.
  Public API of `repo::pull`. Breaking for callers; internal to appspec.
- **`ipfs::add_file`** passes `--raw-leaves --cid-version=1
  --chunker=size-1073741824` so returned CID matches local
  `cid_v1_from_sha256`. Files >1 GB are rejected with a clear error
  (was: silently producing dag-pb CID).
- **`repo publish-index`** is now an alias of `repo publish`
  (behavior unchanged; `--ipns` is opt-in via config).
- **`repo check`** verifies `ipfs_cid` consistency (I2). Legacy non-raw CIDs
  emit a warning (skip); run `repo reindex --backfill-cid` to fix.

### Deprecated

- **`source.ipfs` in `repos.toml`**: use `source.ipns`. Reading emits a
  warning. Removed in v2.
- **`repo init --token NAME`**: use `repo token gen NAME --config PATH`.
  Kept for backward compat, warning emitted.

### Fixed

- `ipfs::add_file` for SIF >256 KB: was producing dag-pb CID unrelated to
  sha256, causing `--pin-ipfs` to fail with "CID mismatch" and `pull --via ipfs`
  to be broken. Now uses raw-leaves with 1 GB chunker, matches local CID.
- `scripts/smoke-e2e.sh`: `repo init --token` -> `repo server init` +
  `repo token gen`; IPNS steps 10/11 (publish + resolve); mock `ipfs` is
  always exported.

### Tests

- 367 unit + integration tests, 0 failed. New:
  - `tests/ipfs_cid.rs` — I1 against real `ipfs add --only-hash`
    (skipped if `ipfs` not in PATH).
  - `tests/ipns.rs` — `publish --ipns`, `resolve`, `pull_from_ipns`,
    fallback `ipns -> url`, mock `ipfs name {publish,resolve}`.
  - `tests/repo_config.rs` — `client init --source-ipns`
    (with/without URL, path+ipns conflict).
  - `tests/repo_e1.rs::add_and_show_roundtrip` — asserts `ipfs_cid`
    is set and consistent with `sif_sha256`.

### Not verified in this release

- `scripts/smoke-e2e.sh --full`: requires `apptainer` + `buildah|podman|docker`.
  Not run in the 0.4.4 build environment.

### Known issues

- SIF >1 GB cannot be pinned via `--pin-ipfs` (would need >1 GB chunker).
  Workaround: `--chunker=size-<larger>` in a fork, or split the SIF.
- Existing repositories built with 0.4.3 may contain legacy dag-pb
  `ipfs_cid` in `meta.json`. `repo check` will warn; `repo reindex
  --backfill-cid` rewrites them to raw.
