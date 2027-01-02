#!/usr/bin/env bash
# Package the desktop-enabled appspec binary as a release tarball.
#
# Usage: scripts/package-desktop-release.sh VERSION ARCH BIN_DIR [OUT_DIR]
#   VERSION  release version (root Cargo.toml)
#   ARCH     x86_64 (currently the only desktop SIF target)
#   BIN_DIR  directory containing `appspec` built with --features desktop
#   OUT_DIR  output directory (default: dist)
set -euo pipefail

VERSION="${1:?version}"
ARCH="${2:-x86_64}"
BIN_DIR="${3:?bin directory}"
OUT_DIR="${4:-dist}"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_BIN="${BIN_DIR}/appspec"

if [ ! -f "$APP_BIN" ]; then
  echo "ERROR: binary not found at $APP_BIN" >&2
  exit 1
fi
strip "$APP_BIN" 2>/dev/null || true

NAME="appspec-desktop-${VERSION}-linux-${ARCH}"
rm -rf "${OUT_DIR}/${NAME}"
mkdir -p "${OUT_DIR}/${NAME}"

# Rename to appspec-desktop; the binary still accepts `appspec-desktop site desktop`.
cp "$APP_BIN" "${OUT_DIR}/${NAME}/appspec-desktop"
chmod 0755 "${OUT_DIR}/${NAME}/appspec-desktop"
cp "$ROOT/README.md" "${OUT_DIR}/${NAME}/README.md"
cp -r "$ROOT/docs" "${OUT_DIR}/${NAME}/docs"
cp "$ROOT/examples/appspec-desktop.appspec" "${OUT_DIR}/${NAME}/appspec-desktop.appspec"

tar -C "$OUT_DIR" -czf "${OUT_DIR}/${NAME}.tar.gz" "$NAME"
( cd "$OUT_DIR" && sha256sum "${NAME}.tar.gz" > "${NAME}.tar.gz.sha256" )

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  echo "desktop_name=${NAME}" >> "$GITHUB_OUTPUT"
fi
echo "packaged: ${NAME}.tar.gz"
ls -lh "${OUT_DIR}/${NAME}.tar.gz" "${OUT_DIR}/${NAME}.tar.gz.sha256"
