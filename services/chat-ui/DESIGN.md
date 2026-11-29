# Chat UI (내부 설계)

계약·path: [`../../deploy/docs/chat-ui.md`](../../deploy/docs/chat-ui.md).  
Gateway: [`../../deploy/docs/gateway-sse-ws.md`](../../deploy/docs/gateway-sse-ws.md).

**이 문서 범위:** Vite SPA · Gateway adapter · agent picker · nginx bake 입력.  
**Non-goals:** Admin ops 화면 · OpenAI façade · OIDC.

---

## 모듈

| 경로 | 역할 |
|------|------|
| `src/lib/aura-gateway-adapter.ts` | invoke → SSE → assistant-ui 호환 yield |
| `src/lib/sources.ts` | `GET /v1/sources` active agents |
| `src/App.tsx` | picker + 스레드 + 메시지 |
| `vite.config.ts` | `base: '/chat/'` |

Adapter `run()`는 assistant-ui `ChatModelAdapter`와 같은 모양(async generator of content parts)이라 이후 `LocalRuntime` 드롭인 가능.

---

## Commands

```bash
cd services/chat-ui
npm ci
npm test
npm run build
```
