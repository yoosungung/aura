//! Exact-match response cache (M5). Semantic similarity cache is a Non-goal.
//!
//! Lab/CI SoR: process-local map + TTL (replica-local). Multi-replica shared store
//! (NATS JetStream KV preferred per ARCHITECTURE §2.2; Redis OK as cache, never as queue)
//! can replace this backend later without changing the key/`aura.cache` contract.

use serde_json::{json, Value};
use std::collections::{hash_map::DefaultHasher, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// Default TTL for cached chat completions (5 minutes).
pub const DEFAULT_CACHE_TTL_MS: u64 = 300_000;

#[derive(Clone)]
struct CacheEntry {
    expires_at_ms: u64,
    body: Value,
}

/// Process-local exact-match cache keyed by tenant-scoped request hash.
pub struct ResponseCache {
    ttl_ms: u64,
    now_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
    store: Mutex<HashMap<String, CacheEntry>>,
}

impl ResponseCache {
    pub fn new(ttl_ms: u64, now_ms: Arc<dyn Fn() -> u64 + Send + Sync>) -> Self {
        Self {
            ttl_ms: ttl_ms.max(1),
            now_ms,
            store: Mutex::new(HashMap::new()),
        }
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        let now = (self.now_ms)();
        let mut map = self.store.lock().unwrap();
        match map.get(key) {
            Some(e) if e.expires_at_ms > now => Some(e.body.clone()),
            Some(_) => {
                map.remove(key);
                None
            }
            None => None,
        }
    }

    pub fn put(&self, key: &str, body: &Value) {
        let now = (self.now_ms)();
        let mut map = self.store.lock().unwrap();
        map.insert(
            key.to_string(),
            CacheEntry {
                expires_at_ms: now.saturating_add(self.ttl_ms),
                body: body.clone(),
            },
        );
    }
}

/// Stable hex key over tenant + resolved model + messages + selected extras.
pub fn exact_match_cache_key(
    tenant_id: &str,
    model: &str,
    messages: &[Value],
    body: &Value,
) -> String {
    let payload = json!({
        "tenant_id": tenant_id,
        "model": model,
        "messages": messages,
        "tools": body.get("tools"),
        "tool_choice": body.get("tool_choice"),
        "max_tokens": body.get("max_tokens"),
        "temperature": body.get("temperature"),
    });
    let raw = serde_json::to_string(&payload).unwrap_or_default();
    let mut hasher = DefaultHasher::new();
    raw.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Attach `aura.cache` marker without dropping other `aura.*` fields.
pub fn mark_cache(mut body: Value, hit: bool, key: &str) -> Value {
    if !body.get("aura").map(|a| a.is_object()).unwrap_or(false) {
        body["aura"] = json!({});
    }
    body["aura"]["cache"] = json!({
        "hit": hit,
        "key": key,
        "kind": "exact_match",
    });
    body
}
