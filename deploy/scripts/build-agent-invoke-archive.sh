#!/usr/bin/env bash
# Build Fission source archive for agent_invoke (nodejs · M3.5/M3.6 layout).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="$ROOT/services/agent-invoke/nodejs"
OUT_DIR="$ROOT/deploy/k8s/agent-invoke"
OUT="$OUT_DIR/archive.zip"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

cp "$SRC/handler.js" "$STAGE/"
cp "$SRC/run-turn-create-agent.js" "$STAGE/" 2>/dev/null || true
cp "$SRC/bundle-turn.js" "$STAGE/" 2>/dev/null || true
cp "$SRC/llm-gateway-model.js" "$STAGE/" 2>/dev/null || true
cp "$SRC/checkpoints.js" "$STAGE/" 2>/dev/null || true
cp "$SRC/nats-deps.js" "$STAGE/" 2>/dev/null || true
cp "$ROOT/services/object-store/get-object.js" "$STAGE/"
cp "$ROOT/services/object-store/bundle-cache.js" "$STAGE/"
cp "$ROOT/services/object-store/bundle-zip.js" "$STAGE/"
cp "$SRC/package.json" "$STAGE/"
# LLM egress client (relative require path rewritten in llm-gateway-model for archive: ./llm-gateway-client.js)
cp "$ROOT/services/llm-gateway/clients/client.js" "$STAGE/llm-gateway-client.js"
# Fission node-env entry (parity with mcp archive)
cat >"$STAGE/index.js" <<'JS'
'use strict';
module.exports = require('./handler');
JS
python3 - "$STAGE/package.json" <<'PY'
import json, pathlib, sys
p = pathlib.Path(sys.argv[1])
data = json.loads(p.read_text()) if p.exists() else {}
data["main"] = "index.js"
data["private"] = True
p.write_text(json.dumps(data, indent=2) + "\n")
PY

(
  cd "$STAGE"
  # Default: vendor `nats` only (stream/resolve). full=package.json deps · 0=sources only.
  # Package goes to storagesvc (URL), not CRD literal.
  INCLUDE_NM=0
  if [[ "${BUILD_INSTALL_DEPS:-nats}" != "0" ]] && command -v npm >/dev/null 2>&1; then
    if [[ "${BUILD_INSTALL_DEPS:-nats}" == "full" ]]; then
      npm install --omit=dev --no-audit --no-fund
    else
      mv package.json package.full.json
      printf '%s\n' '{"name":"aura-agent-invoke","private":true,"type":"commonjs","main":"index.js","dependencies":{"nats":"^2.29.0"}}' >package.json
      npm install --omit=dev --no-audit --no-fund
      mv package.full.json package.json
    fi
    INCLUDE_NM=1
  fi
  rm -f "$OUT"
  if [[ "$INCLUDE_NM" == "1" ]]; then
    zip -qr "$OUT" .
  else
    zip -qr "$OUT" . -x 'node_modules/*'
  fi
)
echo "OK: wrote $OUT ($(wc -c <"$OUT") bytes)"
