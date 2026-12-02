# LLM Gateway response exact-match cache (M5 · §9.4)

계약: [ARCHITECTURE.md](../../ARCHITECTURE.md) §9.4 · §2.2 상태 저장.  
내부: [`../../services/llm-gateway/DESIGN.md`](../../services/llm-gateway/DESIGN.md).  
선행: [`llm-gateway.md`](llm-gateway.md) · [`llm-gateway-fallback-billing.md`](llm-gateway-fallback-billing.md) · [`llm-gateway-router.md`](llm-gateway-router.md).

**이 문서 범위:** `POST /v1/chat/completions` exact-match response cache · 요청 해시 키 · hit 시 공급자 미호출 · 응답 `aura.cache` · 테넌트 스코프.  
**Non-goals:** semantic/similarity cache · embeddings cache · streaming 본배선 · Admin UI · LiteLLM 교체.

---

## SoR (착수 시 고정)

| 환경 | 저장소 |
|------|--------|
| lab / CI | 프로세스 로컬 map + TTL (`ResponseCache`, 기본 300s) — 레플리카 비공유 |
| multi-replica (후속) | **NATS JetStream KV 권장**(ARCHITECTURE §2.2) 또는 Redis **캐시 전용**. Redis를 큐 대용으로 쓰지 않음(§1.1) |

키·`aura.cache` 계약은 백엔드와 무관하다.

---

## 동작

1. 테넌트 rate limit → (`aura-auto`면) 라우트 → **캐시 조회**.
2. 키 = hash(`tenant_id` + **resolved model** + `messages` + 선택 `tools`/`tool_choice`/`max_tokens`/`temperature`).
3. **hit** → 공급자 미호출 · billing 미재기록 · `aura.cache = { hit: true, key, kind: "exact_match" }`.
4. **miss** → 기존 Fallback/circuit → 성공 200만 put · `aura.cache.hit = false`. 4xx/5xx는 캐시하지 않음.
5. 테넌트 간 키 격리(동일 본문이어도 `tenant_id`가 다르면 miss).

---

## 검증

```bash
bash deploy/scripts/check-llm-gateway-cache.sh
cargo test -p aura-llm-gateway
```
