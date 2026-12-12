#!/bin/sh
# Минимальный stdio-smoke: initialize -> tools/list -> appspec_health.
# Использует mock-appspec, реальный build engine не нужен.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
WORKSPACE=$(CDPATH= cd -- "$ROOT/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

find_bin() {
    if [ -n "${BIN:-}" ]; then
        printf "%s\n" "$BIN"
        return 0
    fi
    if [ -n "${APPSPEC_MCP_BIN:-}" ]; then
        printf "%s\n" "$APPSPEC_MCP_BIN"
        return 0
    fi
    for c in \
        "${CARGO_TARGET_DIR:-}/release/appspec-mcp" \
        "$WORKSPACE/target/release/appspec-mcp" \
        "$WORKSPACE/target/debug/appspec-mcp" \
        "$ROOT/target/release/appspec-mcp" \
        "$ROOT/target/debug/appspec-mcp"
    do
        [ -n "$c" ] || continue
        [ -x "$c" ] && { printf '%s\n' "$c"; return 0; }
    done
    command -v appspec-mcp 2>/dev/null || true
}

BIN=$(find_bin)
if [ -z "${BIN:-}" ] || [ ! -x "$BIN" ]; then
    echo "smoke-mcp: appspec-mcp not found" >&2
    echo "  build: cargo build --release --workspace" >&2
    echo "  or:    BIN=/path/to/appspec-mcp $0" >&2
    exit 2
fi
echo "smoke-mcp: using $BIN" >&2

cat > "$TMP/appspec" <<'EOF'
#!/bin/sh
if [ "$1" = "--version" ]; then
  echo "appspec 0.6.36"
fi
exit 0
EOF
chmod +x "$TMP/appspec"

cat > "$TMP/mcp.toml" <<EOF
schema = 1
[mcp]
transports = ["stdio"]
[appspec]
binary = "$TMP/appspec"
allowed_roots = ["$ROOT"]
EOF

{
  printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"1"}}}'
  printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"appspec_health","arguments":{}}}'
} | "$BIN" --config "$TMP/mcp.toml" > "$TMP/out" 2> "$TMP/err"

if ! grep -q '"serverInfo"' "$TMP/out"; then
    echo "smoke-mcp: initialize failed" >&2
    sed -n '1,20p' "$TMP/err" >&2 || true
    exit 1
fi
grep -q '"appspec_health"' "$TMP/out"
grep -q '0.6.36' "$TMP/out"
echo "smoke-mcp: ok"
