#!/usr/bin/env bash
# Package appspec and appspec-mcp release tarballs.
#
# Usage: scripts/package-release.sh VERSION ARCH VARIANT BIN_DIR
#   VERSION  release version (root Cargo.toml)
#   ARCH     x86_64 | aarch64 | riscv64
#   VARIANT  "" for glibc, "musl" for static musl
#   BIN_DIR  directory containing built `appspec` and `appspec-mcp`
set -euo pipefail

VERSION="${1:?version}"
ARCH="${2:?arch}"
VARIANT="${3:-}"
BIN_DIR="${4:?bin directory}"

if [ -n "$VARIANT" ]; then
  LABEL="linux-${VARIANT}"
else
  LABEL="linux"
fi

APP_NAME="appspec-${VERSION}-${LABEL}-${ARCH}"
MCP_NAME="appspec-mcp-${VERSION}-${LABEL}-${ARCH}"
APP_BIN="${BIN_DIR}/appspec"
MCP_BIN="${BIN_DIR}/appspec-mcp"

for bin in "$APP_BIN" "$MCP_BIN"; do
  if [ ! -f "$bin" ]; then
    echo "ERROR: binary not found at $bin" >&2
    exit 1
  fi
  # Binaries are stripped by [profile.release], but keep this best-effort
  # for toolchains that ignore strip for cross targets.
  strip "$bin" 2>/dev/null || true
done

rm -rf "dist/${APP_NAME}" "dist/${MCP_NAME}"
mkdir -p "dist/${APP_NAME}" "dist/${MCP_NAME}"

cp "$APP_BIN" "dist/${APP_NAME}/appspec"
cp README.md "dist/${APP_NAME}/"
cp -r docs "dist/${APP_NAME}/"

cp "$MCP_BIN" "dist/${MCP_NAME}/appspec-mcp"
cp mcp/README.md "dist/${MCP_NAME}/README.md"
cp mcp/config.example.toml "dist/${MCP_NAME}/"

tar -C dist -czf "dist/${APP_NAME}.tar.gz" "${APP_NAME}"
tar -C dist -czf "dist/${MCP_NAME}.tar.gz" "${MCP_NAME}"
( cd dist && sha256sum "${APP_NAME}.tar.gz" > "${APP_NAME}.tar.gz.sha256" )
( cd dist && sha256sum "${MCP_NAME}.tar.gz" > "${MCP_NAME}.tar.gz.sha256" )

if [ -n "${GITHUB_OUTPUT:-}" ]; then
  echo "name=${APP_NAME}" >> "$GITHUB_OUTPUT"
  echo "mcp_name=${MCP_NAME}" >> "$GITHUB_OUTPUT"
fi
echo "packaged: ${APP_NAME}.tar.gz, ${MCP_NAME}.tar.gz"
ls -lh "dist/${APP_NAME}.tar.gz" "dist/${MCP_NAME}.tar.gz" \
  "dist/${APP_NAME}.tar.gz.sha256" "dist/${MCP_NAME}.tar.gz.sha256"
