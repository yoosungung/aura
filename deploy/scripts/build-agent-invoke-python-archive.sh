#!/usr/bin/env bash
# Build Fission deployment archive for agent_invoke python (M3.6).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="$ROOT/services/agent-invoke/python"
OUT_DIR="$ROOT/deploy/k8s/agent-invoke-py"
OUT="$OUT_DIR/archive.zip"
# Match deploy/k8s/runtime-envs python-fastapi-env (Alpine musl · CPython 3.13).
ENV_IMG="${AURA_PYTHON_ENV_IMAGE:-ghcr.io/fission/python-fastapi-env:1.35.0}"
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
  # Never pip -t on macOS host — native wheels break in Alpine env (Exec format / libgcc).
  if [[ "${BUILD_INSTALL_DEPS:-nats}" != "0" ]]; then
    if [[ "${BUILD_INSTALL_DEPS:-nats}" == "full" ]] && [[ -f requirements.txt ]]; then
      if ! command -v docker >/dev/null 2>&1; then
        echo "FAIL: BUILD_INSTALL_DEPS=full needs docker ($ENV_IMG) to vendor musl wheels" >&2
        exit 1
      fi
      docker run --rm \
        -v "$STAGE:/stage" \
        --entrypoint sh \
        "$ENV_IMG" \
        -c 'pip install --no-cache-dir -r /stage/requirements.txt -t /stage >/dev/null && find /stage -type d -name __pycache__ -prune -exec rm -rf {} + 2>/dev/null; true'
    elif command -v docker >/dev/null 2>&1; then
      docker run --rm \
        -v "$STAGE:/stage" \
        --entrypoint sh \
        "$ENV_IMG" \
        -c 'pip install --no-cache-dir "nats-py>=2.16,<3" -t /stage >/dev/null'
    elif command -v pip3 >/dev/null 2>&1; then
      echo "WARN: no docker — nats-py may be host-native; prefer docker for cluster deploys" >&2
      pip3 install 'nats-py>=2.16,<3' -t "$STAGE" >/dev/null
    fi
  fi
  rm -f "$OUT"
  zip -qr "$OUT" .
)
echo "OK: wrote $OUT ($(wc -c <"$OUT") bytes)"
