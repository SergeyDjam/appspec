[English](README.md) | [Русский](README_ru.md)

# appspec

Apptainer SIF builder from a declarative TOML spec. Dockerfile and launcher
are rendered from minijinja templates. Bundles provide composable
environments — base SIF + components + extensions. `appspec repo` provides
a local/remote SIF repository with publishing, search, signing, IPFS and
OCI export.

## Features

- **One spec — every artifact.** Dockerfile, run script, SIF, .desktop,
  launcher — all generated from `*.appspec`.
- **Built-in build templates:** deb, tar, apt, generic, rpm, alpine,
  alpine-slim, electron, full, full-xz, deb-ldd, rpm-ldd, qt-static,
  appimage, appimage-light, static, scratch.
- **Three build engines:** buildah (rootless, OCI-native), podman, docker.
- **Composable bundles:** base SIF + components (chroot/instance/both) +
  extensions from file / URL / IPFS / Open VSX / **local repository**.
- **RPM-style macros:** name, version, bin, optional, default.
- **Dependencies and reproducibility:** `[dependencies]` with
  requires/provides/conflicts/replaces, `[build].base_digest` to pin the
  base image.
- **Local SIF repository (`appspec repo`):** content-addressed blobs,
  RPM-style metadata, search, sign/verify (ed25519), HTTP server,
  push/pull, IPFS pin/pull, OCI export via `oras`.
- **Custom templates:** lookup in places with a predictable priority.
- **Shell completions:** bash, zsh, fish, elvish, powershell.
- **Storefront (`appspec site`):** static catalog with RSS/Atom, i18n,
  theSVG icons, runtime refresh, ordered IPFS/IPNS gateway fallback, and
  `appspec://CID` / `appspec://CID?=install` Start/Install actions.
- **Desktop storefront (`appspec site desktop`):** opt-in pure-Rust window
  (`--features desktop`, `eframe`/`egui`, no WebKitGTK/WebView/GTK/Qt) over
  the same storefront model, sources, refresh, i18n and `appspec://` actions.
- **MCP server (`appspec-mcp`):** workspace member behind `appspec mcp`,
  stdio/Streamable HTTP transports, config and skills.
- **IPFS/IPNS and federation:** external kubo or embedded offline backend
  (`repo ipfs ...`, CARv1 import/export, loopback gateway), IPv4/IPv6/IPNS
  gateways, signed `index.json`, URL/IPFS/IPNS/OCI sources and federated
  read commands via repeated `--repo` / profile `sources`.
- **Package search and lifecycle:** `appspec search` (filters, `--installed`),
  `appspec run <package>` with pull/cache/installed launcher, `appspec install`
  and `appspec uninstall` with user/global scopes and `.desktop` integration.
- **Release SIF artifacts:** release CI builds `appspec-<version>.sif`,
  `appspec-mcp-<version>.sif` and `appspec-site-<version>.sif` on version
  tags via `appspec build` in rootless buildah + apptainer; manual
  `.github/workflows/appspec-sif.yml` remains for ad-hoc builds.
- **Linux packages:** release CI builds a `.deb` for Debian and an
  `.el7.x86_64.rpm` for CentOS 7 with static musl binaries, docs and
  checksums and attaches them to GitHub Releases; manual
  `.github/workflows/appspec-packages.yml` remains for ad-hoc builds.

## Installation

```sh
git clone <repo> appspec
cd appspec
cargo build --release
install -m755 target/release/appspec ~/.local/bin/
```

Runtime dependencies:

| Component | When needed |
|-----------|-------------|
| apptainer | always (SIF build, label inspection) |
| buildah / podman / docker | at least one (for build) |
| ipfs | optional (`repo --pin-ipfs`, `pull --via ipfs`) |
| oras | optional (`repo export-oci`, `pull --from oci://`) |
| curl or wget | bundle extensions by URL |
| unzip | unpack `.vsix` / `.zip` / `.oxt` in bundles |
| tar | unpack `.tar.gz` / `.tgz` in bundles |
| zip | only for `cargo test` (generating test `.vsix`) |
| uidmap, fuse-overlayfs, slirp4netns | optional: rootless buildah setup |

### Release artifacts

GitHub Releases publish prebuilt tarballs and Linux packages with `.sha256`
checksums:

| Artifact | Contents |
|----------|----------|
| `appspec-<ver>-linux-<arch>.tar.gz` | `appspec` (glibc), README, docs |
| `appspec-mcp-<ver>-linux-<arch>.tar.gz` | `appspec-mcp`, README, example config |
| `appspec-<ver>-linux-musl-<arch>.tar.gz` | statically linked `appspec` (Alpine/musl) |
| `appspec-mcp-<ver>-linux-musl-<arch>.tar.gz` | statically linked `appspec-mcp` (Alpine/musl) |
| `appspec-desktop-<ver>-linux-x86_64.tar.gz` | desktop-enabled `appspec` (`--features desktop`), renamed `appspec-desktop`, README/docs |
| `appspec-<ver>.sif` (release CI) | SIF with static musl `appspec`, built in rootless buildah + apptainer |
| `appspec-mcp-<ver>.sif` (release CI) | SIF with `appspec-mcp` from `examples/appspec-mcp.appspec` |
| `appspec-site-<ver>.sif` (release CI) | SIF with `appspec site` + nginx from `examples/appspec-site.appspec` |
| `appspec-desktop-<ver>.sif` (release CI) | SIF with `appspec-desktop` + GUI libraries from `examples/appspec-desktop.appspec` |
| `appspec_<ver>_amd64.deb` (release CI) | Debian package (static musl `appspec`/`appspec-mcp`, docs, completions) |
| `appspec-<ver>-1.el7.x86_64.rpm` (release CI) | RPM package for CentOS 7 (static musl `appspec`/`appspec-mcp`, docs) |

Glibc artifacts are built for `x86_64`, `aarch64`, `riscv64`; static musl
artifacts are built in Alpine for `x86_64` and `aarch64`; the desktop tarball
is built for `x86_64` with `--features desktop`. The SIF artifacts
(`appspec`, `appspec-mcp`, `appspec-site`, `appspec-desktop`) are built by
the tag-only `sif` job in `ci.yml` using the specs in `appspec.appspec` and
`examples/`; the `.deb`/`.rpm` packages are built by the `packages` job in
`ci.yml`; all are attached to GitHub Releases. The manual workflows
`.github/workflows/appspec-sif.yml` and `.github/workflows/appspec-packages.yml`
can build them on demand (see [`docs/engines.md`](docs/engines.md)).

### Bash completion

```sh
# per-user
mkdir -p ~/.local/share/bash-completion/completions
appspec completions bash > ~/.local/share/bash-completion/completions/appspec

# or system-wide
sudo appspec completions bash > /etc/bash_completion.d/appspec
```

The same works for `zsh`, `fish`, `elvish`, `powershell`:

```sh
appspec completions zsh  > ~/.zsh/completions/_appspec
appspec completions fish > ~/.config/fish/completions/appspec.fish
```

## Quick start

Single application:

```sh
appspec gen    examples/strawberry.appspec
appspec build  examples/strawberry.appspec
appspec run    examples/strawberry.appspec
appspec stop   examples/strawberry.appspec
appspec all    examples/strawberry.appspec
appspec clean  examples/strawberry.appspec
```

Arguments after `--` are passed to the executed application:

```sh
appspec run ./appspec-cli.appspec -- --version
appspec run ./appspec-cli.appspec -- ps
appspec run appspec-cli -- gen ./arti.appspec
```

Bundle:

```sh
appspec bundle check examples/vscodium-bundle.appspec
appspec bundle lock  examples/vscodium-bundle.appspec
appspec build examples/vscodium-bundle.appspec
appspec run          examples/vscodium-bundle.appspec
```

`appspec build` is the single entry point for both kinds: it detects
`[package]` vs `[bundle]` in the spec. The old `appspec bundle build`
remains as an alias.

Bundle with extensions (`.vsix` for VSCodium, `.oxt` for LibreOffice):

```sh
# VSCodium: extensions are unpacked into directories, no install step
appspec build examples/vscodium-bundle.appspec

# LibreOffice: .oxt is copied into mount_dir and installed via unopkg
# (put a local .oxt into examples/extensions/ — see the README there)
appspec build -f examples/libreoffice.appspec
appspec build examples/libreoffice-bundle.appspec
appspec run          examples/libreoffice-bundle.appspec
```

SIF repository:

```sh
appspec repo init
appspec repo add examples/strawberry.sif
appspec repo ls
appspec repo show strawberry:1.2.31-1
appspec repo search player

# sign and verify
appspec repo sign
appspec repo verify --pubkey ~/.config/appspec/signing.key.pub

# HTTP server + publish
appspec repo serve --listen 127.0.0.1:8080 &
APPSPEC_REPO_TOKEN=... appspec repo push --to http://127.0.0.1:8080 pkg.sif
appspec repo pull pkg:1.0.0-1 --from http://127.0.0.1:8080 --trusted-key pub.txt

# IPFS
appspec repo add --pin-ipfs pkg.sif
appspec repo publish-index --pin
appspec repo pull pkg:1.0.0-1 --via ipfs

# OCI
appspec repo export-oci --registry ghcr.io/user appspec-index
appspec repo pull pkg:1.0.0-1 --from oci://ghcr.io/user/appspec-index:latest
```

See [`docs/repo.md`](docs/repo.md) for details.

## Commands

| Command | Description |
|---------|-------------|
| `gen SPEC` | Generate Dockerfile and run script |
| `build SPEC [-f]` | gen + image build + SIF |
| `run SPEC\|PKG [--from SRC] [--refresh] [--build]` | Run a local spec/bundle or a repository package (pull/cache/installed launcher); accepts `appspec://CID[?=install]` |
| `stop SPEC` | Stop instance left by `persist = true` (package or bundle) |
| `all SPEC [-f]` | build + run |
| `ps [--json] [--processes]` | Show running Apptainer instances and host processes |
| `cache ls [--kind K] [--sort S] [--paths] [--json]` | List cache entries |
| `cache clean [--kind K] [--older-than D] [--name N] [--min-size S] [--dry-run] [--force]` | Remove cache entries |
| `clean SPEC` | Remove Dockerfile, launcher, SIF, tar, cache |
| `search [Q] [--license L] [--arch A] [--vendor V] [--requires P] [--installed] [--show-installed] [--root REPO]` | Search packages in local/remote/federated repositories |
| `install SPEC\|PKG [--from SRC] [--user\|--global\|--custom]` | Install SIF/bundle from a local spec or repository package |
| `uninstall SPEC\|PKG [--user\|--global]` | Remove installed package files/launcher |
| `ipfs-publish SPEC` | Publish SIF to IPFS |
| `bundle {check,build,ls,add,remove,lock}` | Composable environments |
| `repo {init,add,ls,show,reindex,check,gc,search,sign,verify,serve,push,pull,publish-index,pin,share,resolve,export-oci,ipfs,token,server,client,migrate-config}` | Local / remote SIF repository and IPFS/IPNS operations |
| `completions <SHELL>` | Generate bash/zsh/fish/elvish/powershell completion |
| `mcp [ARGS]` | Run the MCP server (`appspec-mcp`) |
| `site {init,build,check}` | Generate/check a static package storefront |
| `scheme {install,uninstall,status}` | Register the `appspec://CID` URI handler |

## Running instances and cache

~~~sh
appspec ps                      # apptainer instance list
appspec ps --json               # то же в JSON
appspec ps --processes          # + host-процессы apptainer/singularity

appspec cache ls                # run + bundles + icons, с размерами
appspec cache ls --kind bundles --json
appspec cache ls --sort age --paths

appspec cache clean --dry-run
appspec cache clean --kind run
appspec cache clean --older-than 7d
appspec cache clean --name vscodium --dry-run
appspec cache clean --min-size 100M
appspec cache clean --force     # bundles даже при запущенных instance'ах
~~~

Without `--older-than`/`--name`/`--min-size`, `cache clean` removes the
selected cache roots entirely. With filters it removes only matching
top-level entries (launchers, bundle dirs, icons).

Cache locations:

| Kind | Path |
|------|------|
| run | `$XDG_CACHE_HOME/appspec/run` (fallback `$XDG_RUNTIME_DIR`, `/tmp`) |
| bundles | `$APPSPEC_BUNDLE_CACHE` or `$XDG_CACHE_HOME/appspec/bundles` |
| icons | `$XDG_CACHE_HOME/appspec/icons` |

`cache clean` never touches bundle persistent state (`$XDG_DATA_HOME/appspec/bundles`).

## Storefront

`appspec site` generates a static package storefront from `appspec repo`
metadata (HTTP/IPNS runtime, i18n, theSVG icons):

```sh
appspec site init  --source ./repo --out ./site --lang en,ru
appspec site build --config ./site/site.toml --out ./site/public --json
appspec site check --config ./site/site.toml --out ./site/public
```

Storefront also generates RSS/Atom feeds (`--no-feeds` to disable).
`appspec scheme install` registers the `appspec://CID` handler used by the
site’s “Start” and “Install” buttons. Start links to `appspec://CID` and runs
the package directly; Install links to `appspec://CID?=install`. The URI
contains only CID and action; the client resolves it using its own repository
sources and IPFS/gateway settings, installs the package for the current user
and launches it (warning with setup hints if no local IPFS/gateways/sources
can resolve the CID). Past versions in the version history have both actions
too.

GitHub Pages is deployed on push by `pages-build`/`pages` in `ci.yml` and
refreshed by the separate `.github/workflows/pages.yml` workflow every 6
hours (`schedule`) or manually (`workflow_dispatch` with `site_source`,
`ipns_gateway` and `runtime_proxy` inputs). Set `APPSPEC_SITE_SOURCE` (path,
`http(s)://`, `ipns://` or `ipfs://`) and `APPSPEC_IPNS_GATEWAY` as needed;
Pages reuses the x86_64 `appspec` artifact in `ci.yml` and builds `appspec`
from source in `pages.yml`. `pages-check` validates the fixture on pull
requests without deploying. Deploy jobs only publish when
`APPSPEC_SITE_SOURCE` points to working data and refuse a catalog that still
contains fixture data.
For `ipns://`/`ipfs://` set `APPSPEC_IPNS_GATEWAY` (or `--ipns-gateway`) to
an ordered comma-separated list of raw gateways; the first entry has
priority, so put a local gateway first if needed. Invalid or unavailable
responses fall back to the next gateway. Browser-only
`*.ipns.inbrowser.link` cannot be used for builds (it returns 403 to HTTP
clients).

See [`docs/site.md`](docs/site.md) and
[`openspec/changes/add-appspec-storefront/`](openspec/changes/add-appspec-storefront/).

### Release SIF artifacts

On version tags the `sif` job in `.github/workflows/ci.yml` builds three SIFs
in rootless `buildah` + `apptainer`: `appspec-<version>.sif` from
`appspec.appspec`, `appspec-mcp-<version>.sif` from
`examples/appspec-mcp.appspec`, and `appspec-site-<version>.sif` from
`examples/appspec-site.appspec`. It uploads them with `.sha256` files, and
the `release` job attaches them to the GitHub Release together with the
tarballs and Linux packages. For ad-hoc builds there is a separate manual
workflow `.github/workflows/appspec-sif.yml` (`workflow_dispatch`, optional
`ref`/`version` inputs). See [`docs/engines.md`](docs/engines.md).

## MCP server

The MCP server lives in [`mcp/`](mcp/README.md) as a workspace member and
reuses the `appspec` library API:

```sh
cargo build --release --workspace
appspec mcp --config ~/.config/appspec/mcp.toml
```

`appspec mcp` is a thin wrapper that finds the sibling `appspec-mcp` binary
(or one in `PATH`). It supports stdio (default) and Streamable HTTP; see
[`mcp/README.md`](mcp/README.md) and [`openspec/`](openspec/README.md).

## Spec `*.appspec`

TOML. Main sections: `package`, `build`, `runtime`, `install`, `macros`,
`dependencies`. `build.source.type` determines the install method:
`deb`, `rpm`, `tar`, `binary`, or empty string (apt/apk packages only).

Minimal spec:

```toml
[package]
name    = "git"
version = "2.47.2"

[build]
base     = "alpine:3.21"
template = "alpine"

[build.apt]
extra = ["git", "openssh-client", "ca-certificates"]

[build.collect]
binary = "/usr/bin/git"

[build.scratch]
workdir = "/work"
cmd     = ["/usr/bin/git", "--version"]

[runtime]
mode    = "cli"
command = "/usr/bin/git"
```

### `[dependencies]` (E7)

```toml
[dependencies]
requires  = ["gstreamer >= 1.22", "qt6-base"]
provides  = ["music-player"]
conflicts = ["strawberry-nightly"]
```

Rules:
- `requires` — `name [op ver]`, operators `=`, `>=`, `<=`, `>`, `<`, no commas;
- `provides` / `conflicts` / `replaces` — bare package names.

Labels `org.appspec.dependencies.*` are written to the SIF **only if non-empty**
(backwards compatible). `appspec repo add` reads them into `meta.json.requires`
/ `.provides` / `.conflicts`, and `repo search --requires P` filters by
`provides`.

### `[build].base_digest` (E7)

```toml
[build]
base        = "debian:trixie"
base_digest = "sha256:<64 lowercase hex>"
```

`appspec build` replaces `base` with `<repo>@<digest>` (tag is stripped).
Dockerfile gets `FROM debian@sha256:…`, which pins the base forever.

Full reference — in [`docs/spec.md`](docs/spec.md) (Russian).

## Templates

| Template | Base | SIF size | When to use |
|----------|------|----------|-------------|
| deb | Debian | 250 MB | .deb + magicpak |
| tar | Debian | 250 MB | tar + magicpak |
| apt | Debian | 250 MB | apt packages only |
| generic | Debian | 250 MB | empty skeleton |
| rpm | RPM-based | 250 MB | .rpm + magicpak |
| alpine | Alpine | 30-150 MB | apk --root (Go, Rust, Python) |
| alpine-slim | Alpine | 8-50 MB | apk + magicpak (dynamic ELF) |
| electron | Debian | 150-350 MB | Electron/Chromium GUI (minimal runtime) |
| full | Debian | 400-800 MB | fallback for non-standard GUI |
| full-xz | Debian | 400-800 MB | full rootfs with `tar -xf` (gzip/xz/bzip2) |
| deb-ldd | Debian | depends | Qt/GTK GUI with ldd collection |
| rpm-ldd | RPM-based | depends | RPM GUI with ldd collection |
| qt-static | Linux | depends | static Qt build |
| appimage | Debian | depends | AppImage + ldd (Qt/libpython) |
| appimage-light | Debian | smaller | compact AppImage browsers (ladybird/librewolf) |
| static | Alpine | 30 MB | static binary + busybox |
| scratch | Alpine | 30 MB | static binary, CLI-only |

How to choose — [`docs/templates.md`](docs/templates.md) (Russian).
Electron specifics — [`docs/electron.md`](docs/electron.md) (Russian).

## Macros

Expanded in `load_spec` before TOML parsing. Work in fields and in
multiline `setup` and `entry`.

- `%{name}`, `%{version}`, `%{bin}` — from `package`.
- `%{_prefix}`, `%{_bindir}`, `%{_sbindir}`, `%{_libdir}` — distro-specific.
- `%{?optional}` — empty if not set.
- `%{name:default}` — default value.
- `%%` — literal percent.
- User macros — from `[macros]`.

See [`docs/macros.md`](docs/macros.md) (Russian).

## Bundles

A bundle is a composite environment: base SIF + components + extensions.

```toml
[bundle]
name = "vscodium-dev"
base = { spec = "./vscodium.appspec" }

[[components]]
name    = "git"
spec    = "./git.appspec"
provide = "git"

[[extensions]]
name = "ms-azuretools.vscode-docker"
```

Components can be `chroot`, `instance`, or `both`. Extensions can come
from file, cid, url, or online (Open VSX).

### Extension types

`[[extensions]].type` — `vsix` (default), `file`, `archive`, `auto`.
With `auto`, the type is detected from the URL/file suffix
(`.vsix` → vsix, `.oxt`/`.deb`/`.rpm`/`.sh`/`.bin`/`.exe` → file,
`.zip`/`.tar.gz`/`.tgz`/`.tar.xz`/`.tar.bz2`/`.tar` → archive;
online without suffix → vsix).

Behaviour per type:

| `type` | What `appspec build` does | What is mounted | `[bundle.extensions].install` |
|--------|---------------------------|------------------|-------------------------------|
| `vsix` | unpacks the `.vsix` into a directory `<publisher>.<name>-<version>/` under `$BUNDLE_DIR/extensions/` | `$BUNDLE_DIR/extensions/` → `mount_dir` | **not executed** (VSCodium picks up directories from `--extensions-dir` on its own) |
| `file` | copies the file as-is to `$BUNDLE_DIR/extensions/<basename>` | `$BUNDLE_DIR/extensions/` → `mount_dir` | **executed** via `yes yes \| …` (auto-accept EULA: `unopkg`, `.deb`-installers) |
| `archive` | unpacks `.zip`/`.tar.gz` into `<name>-archive/` | `$BUNDLE_DIR/extensions/` → `mount_dir` | **not executed** (user decides what to do with the unpacked directory) |

`[bundle.extensions].mount_dir` — where to mount `$BUNDLE_DIR/extensions`
inside the base instance. Default is `/config/home/.vscodium/extensions` —
the `--extensions-dir` target of VSCodium. For LibreOffice extensions,
override to `/opt/extensions` (see below).

`[bundle.extensions].install` — shell command, executed **only for
`type = "file"`**. Placeholders:

| Placeholder | Value |
|-------------|-------|
| `{file}` | path inside `mount_dir` (`<mount_dir>/<basename>`) |
| `{target}` | alias for `{file}` (backwards compat with old specs) |
| `{name}` | `ext.id` (for `type = "file"` — `ext.name`) |
| `{id}` | `ext.id` |
| `{version}` | version (for `type = "file"` — `"1"`) |

#### Example: VSCodium + `.vsix`

```toml
[bundle]
name = "vscodium-dev"
base = { spec = "./vscodium.appspec" }

[[extensions]]
name = "opentofu"
file = "./extensions/opentofu-0.6.3.vsix"
type = "vsix"

[[extensions]]
name = "ms-azuretools.vscode-docker"
```
- `mount_dir` is not set — default `/config/home/.vscodium/extensions` is used.
- `install` is not needed — `.vsix` are unpacked into directories, VSCodium sees them directly.

#### Example: LibreOffice + `.oxt`

```toml
[bundle.extensions]
mount_dir = "/opt/extensions"
install   = "unopkg add --shared {file}"

[[extensions]]
name = "grammalecte"
file = "./extensions/Grammalecte-fr-v2.1.3.oxt"
type = "file"
```
- `mount_dir = "/opt/extensions"` — dedicated path so it does not clash with VSCodium.
- `install` runs as `yes yes 2>/dev/null | unopkg add --shared /opt/extensions/Grammalecte-fr-v2.1.3.oxt` (EULA accepted automatically).

#### Extension sources

`[[extensions]]` contains exactly one of `file` | `cid` | `url`, or none
(online via Open VSX, only for `type = "vsix"`).

- `file = "./path.vsix"` — local (relative to `bundle.appspec`).
- `url = "https://…"` — downloaded to `$BUNDLE_DIR/extensions/<basename>` on `appspec build`. Direct URLs on many sites change per release; for reproducibility prefer `file =`.
- `cid = "bafy…"` — IPFS, `ipfs get` into `$BUNDLE_DIR/extensions/<cid>.bin`.

Full example with all types — `examples/libreoffice-bundle.appspec`.
Instructions for local `.oxt`/`.vsix` — `examples/extensions/README.md`.

### `spec` (universal source) and `bundle.lock`

```toml
[bundle]
name = "vscodium-dev"
base = { spec = "vscodium:1.135.06055" }

[[components]]
name    = "git"
spec    = "git:2.47.2"
provide = "git"
```

`spec = "name[:ver]"` resolves through `index.json` (`$APPSPEC_REPO`) with
the same rules as `appspec run`: no version means `latest`, `git:2.47.2`
means the max release of that version, and `git:2.47.2-1` is exact.
Without `/`, a value ending in `.appspec` is tried locally first, then as
`name:latest`. The old `repo = "name:ver"` form is a deprecated alias and
will be removed in 0.7.0.

`appspec bundle lock` creates `bundle.lock.toml` with `sif_sha256` and
`spec_sha256` for the base and each repo-ref component, storing canonical
`name:version-release` refs. `appspec build` verifies `sif_sha256`: on
drift — warning, but goes with the fresh index.

Full description — [`docs/bundles.md`](docs/bundles.md) (Russian).

## SIF repository (`appspec repo`)

The local repository is built on metadata compiled into the SIF at
`appspec build` time (labels `org.appspec.*`). The SIF is the source of
truth; the repository is an index on top of it.

### Configuration

Phase 1: **two independent configs**, both outside the repository root.

* **Server** (`repo-server.toml`) — one repository: `[repo].root`,
  `[policy]`, `[signing]`, `[server]`, `[[server.tokens]]`, `[server.tls]`.
* **Client** (`repos.toml`) — named source profiles:
  `source = { path | url | ipns }` (legacy `ipfs` field is deprecated),
  optional `sources` for federation, `token`, `trusted_keys`,
  `allow_unsigned`, `share`.

Full reference — [`docs/repo-config.md`](docs/repo-config.md).

```sh
# Server: data-only root + external config
appspec repo init /srv/repo --config ~/.config/appspec/repo-server.toml
appspec repo server init --root /srv/repo      # if root already exists
appspec repo migrate-config /srv/repo          # import legacy <root>/config.toml

# Client: source profile
appspec repo client init \
    --profile corp \
    --source-url http://repo.corp:8080 \
    --token-env APPSPEC_REPO_TOKEN \
    --default
appspec repo client ls
```

Repository root is **data-only** (`index.json`, `blobs/`, `packages/`,
`refs/`, `.lock`). `config.toml` inside root is no longer created; legacy is
supported with a warning and `migrate-config`.

### Quick cycle

```sh
appspec repo init /srv/repo --config ~/.config/appspec/repo-server.toml
appspec repo add pkg.sif
appspec repo check [--deep]
appspec repo gc [--dry-run] [--keep N]
appspec search demo --root /srv/repo
appspec search --installed
```

### Tokens (server-side)

```sh
# Generate, plaintext shown once in stdout
appspec repo token gen ci

# Straight to file (for CI), octal mode like chmod
appspec repo token gen ci --write-file /run/secrets/ci --mode 0400

appspec repo token ls
appspec repo token check ci --file /run/secrets/ci    # exit 0/1
appspec repo token rm ci
```

`repo token gen` writes **only sha256** into server config. Plaintext is
never persisted.

### Publishing

```sh
# 1. Server
appspec repo serve --listen 127.0.0.1:8844
# (if ~/.config/appspec/repo-server.toml exists, --root/--config not needed)

# 2. Push (three ways to set destination)
APPSPEC_REPO_TOKEN=… appspec repo push pkg.sif --to http://127.0.0.1:8844
APPSPEC_REPO=http://127.0.0.1:8844 APPSPEC_REPO_TOKEN=… appspec repo push pkg.sif
APPSPEC_REPO_TOKEN=… appspec repo push pkg.sif    # if a default profile exists

# 3. Pull with signature verification
appspec repo pull pkg:1.0.0-1 --profile corp --trusted-key pub.txt
```

**`$APPSPEC_REPO_TOKEN` is the token only**, not the destination. If only
that is set, `push` returns `no destination`.

**`--profile NAME`** is a client-config profile, not a token name. Do not
confuse with `repo token gen NAME`.

**Fail-closed:** if `~/.config/appspec/trusted-keys.toml` has at least one
key, `pull --from URL` requires a valid `index.json` signature.

### Signatures (E5)

```sh
appspec repo sign                           # pubkey is written back to server config
appspec repo sign --config /etc/appspec/repo-server.toml
appspec repo verify --pubkey pub.txt
```

Scheme: ed25519 over JCS canonicalisation (RFC 8785) of `index.json`
without the `signature` field. Private key: `[signing].key` (server config)
→ `--key` → `$APPSPEC_SIGNING_KEY` → `~/.config/appspec/signing.key`.

### IPFS/IPNS and OCI (E6/E8)

```sh
# external kubo or embedded offline blockstore ([ipfs] backend)
appspec repo add --pin-ipfs pkg.sif
appspec repo publish-index --pin
appspec repo publish --ipns                # requires [ipfs].ipns_key
appspec repo resolve --trace k51...       # debug IPNS resolution
appspec repo pull pkg:1.0.0-1 --via ipfs
appspec repo pull pkg:1.0.0-1 --from ipns://k51...
appspec repo pull pkg:1.0.0-1 --from ipfs://<cid>   # raw or directory CID

# embedded backend, CARv1 and read-only loopback gateway
appspec repo ipfs id
appspec repo ipfs keygen appspec-corp
appspec repo ipfs export-car repo.car
appspec repo ipfs gateway --listen 127.0.0.1:8844

# OCI
appspec repo export-oci --registry ghcr.io/user appspec-index
appspec repo pull pkg:1.0.0-1 --from oci://ghcr.io/user/appspec-index:latest
```

Resolution order for IPNS/IPFS: cache → active backend (external kubo or
embedded) → HTTP gateways from `APPSPEC_IPNS_GATEWAY` (ordered, first has
priority) → signature check → `ipfs_cid` blob with sha256 verification.
Read commands accept multiple `--repo`/`--root` flags (or profile
`[[repos.sources]]`) and merge federated indexes.

### Discovery

* `repo-server.toml`: `--config`/`-c` → `$APPSPEC_REPO_SERVER_CONFIG` → XDG
  → `/etc` → legacy `<root>/config.toml` (warning).
* `repos.toml`: `--client-config` → `$APPSPEC_REPO_CLIENT_CONFIG` → XDG → `/etc`.

`repo serve` with no flags works if a server config is found: `[repo].root`
becomes the "current repository".
## Environment variables

| Variable | Meaning |
|---|---|
| `APPSPEC_ENGINE` | docker / podman / buildah |
| `BUILDAH_ISOLATION` | oci (default) / chroot |
| `APPSPEC_DEV` | 1 — look for templates in workspace/templates/ |
| `APPSPEC_TEMPLATE_PATH` | Extra template directories |
| `APPSPEC_CONFIG_PATH` | Extra config directories |
| `APPSPEC_BUNDLE_CACHE` | Bundle cache directory |
| `APPSPEC_BUNDLE_HOME` | Bundle state directory |
| `APPSPEC_DISABLE_KVM` | 1 — do not bind `/dev/kvm` into bundles (force QEMU TCG) |
| `APPSPEC_REPO` | Path \| URL \| profile name. Local commands need a path; read/pull/push also accept URL or profile name |
| `APPSPEC_REPO_TOKEN` | Token only, for `repo push`. Not the destination. |
| `APPSPEC_REPO_SERVER_CONFIG` | Path to `repo-server.toml` (after `--config`) |
| `APPSPEC_REPO_CLIENT_CONFIG` | Path to `repos.toml` |
| `APPSPEC_SIGNING_KEY` | Private ed25519 key (after `[signing].key`) |
| `APPSPEC_APPTAINER` | `apptainer` binary (for mocks) |
| `APPSPEC_IPFS` | `ipfs` binary (for mocks) |
| `APPSPEC_ORAS` | `oras` binary (for mocks) |
| `APPSPEC_IPNS_GATEWAY` | Ordered comma-separated HTTP IPNS/IPFS gateways (alias `APPSPEC_IPFS_GATEWAY`) |
| `APPSPEC_IPNS_TIMEOUT` | IPNS resolve timeout seconds (default 30) |
| `APPSPEC_IPNS_CACHE_TTL` / `APPSPEC_IPNS_NEGATIVE_TTL` | Resolved-CID cache / negative cache TTL seconds |
| `APPSPEC_IPNS_CACHE_DIR` | IPNS cache directory |
| `APPSPEC_IPNS_LIFETIME` | IPNS record lifetime (default `8760h`) |
| `APPSPEC_IPFS_BACKEND` | `external` (kubo) or `embedded` |
| `APPSPEC_IPFS_STORE` | Embedded blockstore directory |
| `APPSPEC_IPFS_NETWORK`, `APPSPEC_IPFS_PEERS` | Embedded backend network (`offline`/`http`) and HTTP peer allowlist |
| `APPSPEC_IPFS_SHARE` | Client seed mode: `on`/`off`/`ask` |
| `APPSPEC_SITE_SOURCE`, `APPSPEC_IPNS_PROXY` | Storefront source and runtime proxy override |
| `APPSPEC_NO_ICON_FALLBACK`, `APPSPEC_ICON_BASE_URL` | Disable or override theSVG icon fallback |
| `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_DATA_DIRS` | Standard XDG |
## Tests

```sh
cargo test --release                       # core unit + integration tests
cargo test --release --locked -p appspec-mcp  # MCP workspace member
cargo test --release --bin appspec         # only unit tests of the bin crate
./scripts/smoke-e2e.sh                     # e2e (auto: full if possible, else mock)
./scripts/smoke-e2e.sh --full              # requires apptainer + build-engine
./scripts/smoke-e2e.sh --mock              # no external dependencies
```

Coverage includes:
- `tests/cli.rs`, `tests/*.rs` (repo e1/e3–e10, bundles, extensions) —
  CLI, repository, signing/TLS, bundles, IPFS/OCI mocks;
- `tests/ipns.rs`, `tests/ipfs_embedded.rs`, `tests/repo_pin.rs`,
  `tests/repo_share.rs`, `tests/repo_directory.rs`, `tests/repo_federation.rs`
  — IPNS resolution/cache, embedded blockstore/HTTP peers/gateway, CAR,
  sharing, directory CID and index federation;
- `tests/site_*.rs`, `tests/scheme_install.rs` — storefront build/runtime,
  gateway fallback, i18n, feeds, `appspec://CID[?=install]` flows;
- unit tests in `src/bundle/loader.rs`, `src/bundle/model.rs`,
  `src/bundle/codegen.rs`, `src/site/*`, `src/main.rs` — bundles, template
  rendering, config, URI parsing and helper logic.

## Documentation

- [`docs/spec.md`](docs/spec.md) — `*.appspec` reference (Russian).
- [`docs/templates.md`](docs/templates.md) — templates, choice, custom (Russian).
- [`docs/electron.md`](docs/electron.md) — Electron/Chromium build notes (Russian).
- [`docs/site.md`](docs/site.md) — static package storefront (Russian).
- [`docs/bundles.md`](docs/bundles.md) — composite environments (Russian).
- [`docs/macros.md`](docs/macros.md) — macros (Russian).
- [`docs/engines.md`](docs/engines.md) — buildah/podman/docker and release SIF build (Russian).
- [`docs/troubleshooting.md`](docs/troubleshooting.md) — common problems (Russian).
- [`docs/repo-config.md`](docs/repo-config.md) — `repo-server.toml` / `repos.toml` reference (Russian).
- [`docs/repo.md`](docs/repo.md) — local/remote SIF repository, IPFS/IPNS, federation (Russian).
- [`docs/roadmap.md`](docs/roadmap.md) — current status and remaining work (Russian).

## IPNS (mutable repository name)

Since 0.4.4 a repository can be addressed by IPNS. The index is still
a regular IPFS object; IPNS gives it a stable, mutable name.

```sh
# Server: publish index via IPNS (requires [ipfs].ipns_key)
appspec repo publish --ipns

# Client: resolve via IPNS, fall back to HTTP if IPNS is slow
appspec repo pull pkg:1.0.0-1 --from ipns://k51...
# Or via profile (fallback chain: ipns -> url)
appspec repo pull pkg:1.0.0-1 --profile corp
```

For configuration (`[ipfs].ipns_key`, `source.ipns`), gateway list
(`APPSPEC_IPNS_GATEWAY`), latency and fail-closed semantics see
[`docs/repo.md`](docs/repo.md) and [`docs/repo-config.md`](docs/repo-config.md).

## License

GPL-2.0-or-later. See [LICENSE](LICENSE) for the full text.
