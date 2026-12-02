#!/usr/bin/env bash
# M5 static gate: LLM Gateway response exact-match cache (ARCHITECTURE §9.4).
# Exit 0 on PASS. Non-goals: semantic cache · live Redis/KV · streaming.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DOC="$ROOT/deploy/docs/llm-gateway-cache.md"
DESIGN="$ROOT/services/llm-gateway/DESIGN.md"
RS_CACHE="$ROOT/services/llm-gateway/src/cache.rs"
RS_LIB="$ROOT/services/llm-gateway/src/lib.rs"
ARCH="$ROOT/ARCHITECTURE.md"
ROADMAP="$ROOT/ROADMAP.md"
SETUP="$ROOT/deploy/SETUP.md"
AGENTS="$ROOT/AGENTS.md"

fail() { echo "FAIL: $*" >&2; exit 1; }
ok() { echo "OK: $*"; }

[[ -f "$DOC" ]] || fail "missing $DOC"
[[ -f "$DESIGN" ]] || fail "missing $DESIGN"
[[ -f "$RS_CACHE" ]] || fail "missing Rust cache.rs"
[[ -f "$RS_LIB" ]] || fail "missing Rust lib.rs"

grep -Eq 'exact_match_cache_key|ResponseCache|aura\.cache|mark_cache' "$RS_CACHE" \
  || fail "cache.rs must export exact-match ResponseCache + key"
grep -Eq 'ResponseCache|exact_match_cache_key|aura\.cache|cache' "$RS_LIB" \
  || fail "Rust gateway must wire ResponseCache into chat_completions"

grep -Eqi 'Non-goals' "$DOC" || fail "doc must state Non-goals"
grep -Eq 'exact-match|exact_match|aura\.cache' "$DOC" || fail "doc must describe exact-match + aura.cache"
grep -Eq 'JetStream KV|프로세스 로컬|Redis' "$DOC" || fail "doc must fix cache SoR"
grep -q 'llm-gateway-cache.md' "$DESIGN" || fail "DESIGN must link llm-gateway-cache.md"
grep -Eq 'ResponseCache|exact-match|aura\.cache|cache\.rs' "$DESIGN" \
  || fail "DESIGN must mention response cache"

grep -Eq 'llm-gateway-cache\.md|exact-match cache|response exact-match' "$ARCH" \
  || fail "ARCHITECTURE must link response cache"
grep -Eq '\[x\].*exact-match cache|\[x\].*response exact-match|\[x\].*llm-gateway-cache' "$ROADMAP" \
  || fail "ROADMAP exact-match cache checkbox must be [x]"
grep -q 'check-llm-gateway-cache' "$SETUP" \
  || fail "SETUP must name check-llm-gateway-cache.sh"
grep -Eq 'llm-gateway-cache|exact-match cache|response cache' "$AGENTS" \
  || fail "AGENTS must mention response cache"

(cd "$ROOT" && cargo test -p aura-llm-gateway --quiet) || fail "cargo test -p aura-llm-gateway failed"

ok "llm-gateway response exact-match cache"
echo "check-llm-gateway-cache: PASS"
