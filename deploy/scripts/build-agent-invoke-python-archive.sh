#!/usr/bin/env bash
# Build Fission deployment archive for agent_invoke python (M3.6).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="$ROOT/services/agent-invoke/python"
OUT_DIR="$ROOT/deploy/k8s/agent-invoke-py"
OUT="$OUT_DIR/archive.zip"
mkdir -p "$OUT_DIR"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

cp "$SRC/handler.py" "$STAGE/"
cp "$SRC/nats_deps.py" "$STAGE/" 2>/dev/null || true
cp "$SRC/run_turn.py" "$STAGE/" 2>/dev/null || true
cp "$SRC/bundle_turn.py" "$STAGE/" 2>/dev/null || true
cp "$SRC/llm_gateway_model.py" "$STAGE/" 2>/dev/null || true
# LLM egress client (archive layout: llm_gateway_client.py next to llm_gateway_model.py)
cp "$ROOT/services/llm-gateway/clients/client.py" "$STAGE/llm_gateway_client.py"
cp "$ROOT/services/object-store/get_object.py" "$STAGE/"
cp "$ROOT/services/object-store/bundle_cache.py" "$STAGE/"
cp "$ROOT/services/object-store/bundle_zip.py" "$STAGE/"
cp "$SRC/requirements.txt" "$STAGE/" 2>/dev/null || true
# Fission python-fastapi-env entry: handler.main(request) (Function package.functionName).
(
  cd "$STAGE"
  # Default: vendor nats-py only (storagesvc URL Package). full=requirements.txt · 0=sources only.
  if [[ "${BUILD_INSTALL_DEPS:-nats}" != "0" ]] && command -v pip3 >/dev/null 2>&1; then
    if [[ "${BUILD_INSTALL_DEPS:-nats}" == "full" ]] && [[ -f requirements.txt ]]; then
      pip3 install -r requirements.txt -t "$STAGE" >/dev/null
    else
      pip3 install 'nats-py>=2.16,<3' -t "$STAGE" >/dev/null
    fi
  fi
  rm -f "$OUT"
  zip -qr "$OUT" .
)
echo "OK: wrote $OUT ($(wc -c <"$OUT") bytes)"
