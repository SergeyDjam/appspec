#!/usr/bin/env bash
# Build an RPM package (.rpm) for appspec targeting CentOS 7 (el7).
#
# Usage: scripts/package-rpm.sh VERSION ARCH BIN_DIR OUT_DIR
#   VERSION  package version (Cargo.toml)
#   ARCH     x86_64
#   BIN_DIR  directory containing static appspec and appspec-mcp binaries
#   OUT_DIR  output directory
#
# The package ships static musl binaries (no glibc/libstdc++ Requires) and
# uses an xz payload, which CentOS 7's rpm 4.11 understands. AutoReqProv is
# disabled intentionally so packages built on a newer build host do not gain
# dependencies that are unavailable on el7.
set -euo pipefail

VERSION="${1:?version}"
ARCH="${2:-x86_64}"
BIN_DIR="${3:?binary directory}"
OUT_DIR="${4:-dist}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_BIN="$BIN_DIR/appspec"
MCP_BIN="$BIN_DIR/appspec-mcp"

for bin in "$APP_BIN" "$MCP_BIN"; do
  if [ ! -f "$bin" ]; then
    echo "ERROR: binary not found: $bin" >&2
    exit 1
  fi
done

if ! command -v rpmbuild >/dev/null 2>&1; then
  echo "ERROR: rpmbuild not found (install rpm-build / rpm)" >&2
  exit 1
fi

TOPDIR="$(mktemp -d)"
trap 'rm -rf "$TOPDIR"' EXIT

mkdir -p "$TOPDIR"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
install -m 0755 "$APP_BIN" "$TOPDIR/SOURCES/appspec"
install -m 0755 "$MCP_BIN" "$TOPDIR/SOURCES/appspec-mcp"
install -m 0644 "$ROOT/README.md" "$TOPDIR/SOURCES/README.md"
install -m 0644 "$ROOT/CHANGELOG.md" "$TOPDIR/SOURCES/CHANGELOG.md"
install -m 0644 "$ROOT/LICENSE" "$TOPDIR/SOURCES/LICENSE"

# CentOS 7 uses Release "1.el7"; build on a newer host must keep xz payload
# and avoid debuginfo/auto dependencies.
cat > "$TOPDIR/SPECS/appspec.spec" <<EOF
%global debug_package %{nil}
%global __strip /bin/true
Name: appspec
Version: ${VERSION}
Release: 1.el7
Summary: Apptainer SIF builder from declarative TOML specs
License: GPL-2.0-or-later
URL: https://example.invalid/appspec
Source0: appspec
Source1: appspec-mcp
Source2: README.md
Source3: LICENSE
Source4: CHANGELOG.md
BuildArch: ${ARCH}
AutoReqProv: no
Requires: ca-certificates

%description
appspec generates Dockerfiles and launchers from *.appspec specs, builds
OCI/SIF images with buildah/podman/docker and apptainer, manages composable
bundles and a content-addressed package repository.

%install
install -d %{buildroot}/usr/bin
install -m 0755 %{SOURCE0} %{buildroot}/usr/bin/appspec
install -m 0755 %{SOURCE1} %{buildroot}/usr/bin/appspec-mcp
install -d %{buildroot}/usr/share/doc/appspec
install -m 0644 %{SOURCE2} %{buildroot}/usr/share/doc/appspec/README.md
install -m 0644 %{SOURCE4} %{buildroot}/usr/share/doc/appspec/CHANGELOG.md
install -d %{buildroot}/usr/share/licenses/appspec
install -m 0644 %{SOURCE3} %{buildroot}/usr/share/licenses/appspec/LICENSE

%files
/usr/bin/appspec
/usr/bin/appspec-mcp
/usr/share/doc/appspec/README.md
/usr/share/doc/appspec/CHANGELOG.md
/usr/share/licenses/appspec/LICENSE
EOF

if ! rpmbuild \
  --define "_topdir $TOPDIR" \
  --define "_binary_payload w2.xzdio" \
  --define "_source_payload w2.xzdio" \
  --define "_build_id_links none" \
  --target "$ARCH" \
  -bb "$TOPDIR/SPECS/appspec.spec" \
  >"$TOPDIR/rpmbuild.log" 2>&1; then
  echo "ERROR: rpmbuild failed" >&2
  cat "$TOPDIR/rpmbuild.log" >&2
  exit 1
fi

RPM_SRC="$TOPDIR/RPMS/$ARCH/appspec-${VERSION}-1.el7.${ARCH}.rpm"
if [ ! -f "$RPM_SRC" ]; then
  echo "ERROR: rpmbuild did not produce $RPM_SRC" >&2
  cat "$TOPDIR/rpmbuild.log" >&2
  find "$TOPDIR/RPMS" -maxdepth 3 -type f >&2 || true
  exit 1
fi

mkdir -p "$OUT_DIR"
RPM="$OUT_DIR/appspec-${VERSION}-1.el7.${ARCH}.rpm"
cp "$RPM_SRC" "$RPM"
( cd "$OUT_DIR" && sha256sum "$(basename "$RPM")" > "$(basename "$RPM").sha256" )

echo "packaged: $RPM"
ls -lh "$RPM" "$RPM.sha256"
