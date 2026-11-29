//! aura-gateway — HTTP surface with JetStream publish + Core SSE pump.

use aura_gateway::{
    authorize_ws, build_resolve_request, handle_submit_http_with_runtime,
    runtime_stamp_from_resolve, Limits, MemoryKv, Principal, RunRegistry, TenantRateLimiter,
    RPC_CONTROL_RESOLVE, TASK_AGENT_INVOKE,
};
use async_nats::jetstream;
use axum::extract::{Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use bytes::Bytes;
use futures_util::stream::{self, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, Notify};

struct RunHub {
    frames: Mutex<Vec<String>>,
    notify: Notify,
    done: AtomicBool,
}

struct AppState {
    registry: RunRegistry,
    limiter: TenantRateLimiter,
    nats: Option<async_nats::Client>,
    js: Option<jetstream::Context>,
    /// Per-run buffered fan-out (Core is lossy; SSE may attach late).
    streams: Mutex<HashMap<String, Arc<RunHub>>>,
}

#[tokio::main]
async fn main() {
    let kv = Arc::new(MemoryKv::new());
    let now = Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    });

    let nats_url = std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4222".into());
    let (nats, js) = match async_nats::connect(&nats_url).await {
        Ok(client) => {
            let js = jetstream::new(client.clone());
            tracing::info!("nats connected {nats_url}");
            (Some(client), Some(js))
        }
        Err(e) => {
            tracing::error!(
                "nats connect failed ({nats_url}): {e} — publish/SSE live path unavailable"
            );
            (None, None)
        }
    };

    let state = Arc::new(AppState {
        registry: RunRegistry::new(),
        limiter: TenantRateLimiter::new(kv, Limits::default(), now),
        nats,
        js,
        streams: Mutex::new(HashMap::new()),
    });

    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/v1/agent/invoke", post(invoke))
        .route("/v1/runs/{run_id}/events", get(sse_events))
        .route("/v1/runs/{run_id}/ws", get(ws_authorize))
        .with_state(state);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8080);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    tracing::info!("aura-gateway listening on {addr}");
    axum::serve(listener, app).await.unwrap();
}

fn principal_from(headers: &axum::http::HeaderMap) -> Principal {
    Principal {
        id: headers
            .get("x-aura-principal-id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string(),
        tenant_id: headers
            .get("x-aura-tenant-id")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string(),
    }
}

async fn ensure_run_pump(state: &AppState, run_id: &str, subject: &str) -> Arc<RunHub> {
    {
        let guard = state.streams.lock().await;
        if let Some(hub) = guard.get(run_id) {
            return hub.clone();
        }
    }
    let hub = Arc::new(RunHub {
        frames: Mutex::new(Vec::new()),
        notify: Notify::new(),
        done: AtomicBool::new(false),
    });
    {
        let mut guard = state.streams.lock().await;
        if let Some(existing) = guard.get(run_id) {
            return existing.clone();
        }
        guard.insert(run_id.to_string(), hub.clone());
    }

    if let Some(nc) = state.nats.clone() {
        let hub_bg = hub.clone();
        let subject = subject.to_string();
        tokio::spawn(async move {
            let Ok(mut sub) = nc.subscribe(subject).await else {
                hub_bg.done.store(true, Ordering::SeqCst);
                hub_bg.notify.notify_waiters();
                return;
            };
            while let Some(msg) = sub.next().await {
                let data = String::from_utf8_lossy(&msg.payload).to_string();
                let terminal =
                    data.contains("\"run.completed\"") || data.contains("\"type\":\"error\"");
                {
                    let mut frames = hub_bg.frames.lock().await;
                    frames.push(data);
                }
                hub_bg.notify.notify_waiters();
                if terminal {
                    hub_bg.done.store(true, Ordering::SeqCst);
                    hub_bg.notify.notify_waiters();
                    break;
                }
            }
            hub_bg.done.store(true, Ordering::SeqCst);
            hub_bg.notify.notify_waiters();
        });
    }
    hub
}

async fn resolve_runtime_stamp(
    nats: &async_nats::Client,
    principal: &Principal,
    agent: &str,
    version: &str,
) -> Result<aura_gateway::ResolvedRuntime, (u16, Value)> {
    let req = build_resolve_request(principal, agent, version);
    let payload = Bytes::from(serde_json::to_vec(&req).unwrap_or_default());
    let msg = nats
        .send_request(
            RPC_CONTROL_RESOLVE,
            async_nats::Request::new()
                .timeout(Some(Duration::from_secs(5)))
                .payload(payload),
        )
        .await
        .map_err(|e| {
            (
                502,
                json!({ "error": format!("resolve_transport:{e}") }),
            )
        })?;
    let done: Value = serde_json::from_slice(&msg.payload).map_err(|e| {
        (
            502,
            json!({ "error": format!("resolve_decode:{e}") }),
        )
    })?;
    runtime_stamp_from_resolve(&done).map_err(|e| (e.status, json!({ "error": e.message })))
}

async fn invoke(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> (axum::http::StatusCode, Json<Value>) {
    let principal = principal_from(&headers);
    let agent = body.get("agent").and_then(|v| v.as_str()).unwrap_or("");
    let version = body.get("version").and_then(|v| v.as_str()).unwrap_or("");

    let resolved = if let Some(nc) = state.nats.as_ref() {
        if agent.is_empty() || version.is_empty() {
            None
        } else {
            match resolve_runtime_stamp(nc, &principal, agent, version).await {
                Ok(r) => Some(r),
                Err((status, err)) => {
                    return (
                        axum::http::StatusCode::from_u16(status)
                            .unwrap_or(axum::http::StatusCode::BAD_GATEWAY),
                        Json(err),
                    );
                }
            }
        }
    } else {
        None
    };

    let js = state.js.clone();
    let state_pump = state.clone();
    let (status, out) = handle_submit_http_with_runtime(
        &body,
        &principal,
        &state.registry,
        &state.limiter,
        resolved.as_ref(),
        move |subject, task| {
            let Some(js) = js else {
                return Err("nats_unavailable".into());
            };
            let run_id = task
                .get("run_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let stream_subject = format!("aura.stream.{run_id}");
            // Start Core pump BEFORE JetStream publish so early frames are buffered.
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    let _ = ensure_run_pump(&state_pump, &run_id, &stream_subject).await;
                    tokio::time::sleep(Duration::from_millis(40)).await;
                })
            });
            let payload = Bytes::from(serde_json::to_vec(&task).unwrap_or_default());
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(async {
                    js.publish(subject, payload)
                        .await
                        .map_err(|e| format!("nats_publish_failed:{e}"))?
                        .await
                        .map_err(|e| format!("nats_publish_ack_failed:{e}"))?;
                    Ok::<(), String>(())
                })
            })
        },
    )
    .await;
    let body = if out.get("error").is_some() || status == 202 {
        out
    } else {
        json!({ "error": "submit_failed" })
    };
    (
        axum::http::StatusCode::from_u16(status)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        Json(body),
    )
}

async fn sse_events(
    State(state): State<Arc<AppState>>,
    Path(run_id): Path<String>,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    let principal = principal_from(&headers);
    let subject = match authorize_ws(&run_id, &principal, &state.registry) {
        Ok(s) => s,
        Err(e) => {
            let status = axum::http::StatusCode::from_u16(e.status)
                .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
            return (status, Json(json!({ "error": e.message }))).into_response();
        }
    };

    if state.nats.is_none() {
        return (
            axum::http::StatusCode::OK,
            Json(json!({
                "ok": true,
                "content_type": "text/event-stream",
                "subject": subject,
                "note": "stream_pump_deferred_to_canary"
            })),
        )
            .into_response();
    }

    let hub = ensure_run_pump(&state, &run_id, &subject).await;
    let meta = Event::default().event("subject").data(subject);
    let frames = stream::once(async move { Ok::<Event, Infallible>(meta) }).chain(
        stream::unfold((hub, 0usize, false), |(hub, idx, stop)| async move {
            if stop {
                return None;
            }
            let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
            loop {
                let next = {
                    let frames = hub.frames.lock().await;
                    if idx < frames.len() {
                        let data = frames[idx].clone();
                        let terminal = data.contains("\"run.completed\"")
                            || data.contains("\"type\":\"error\"");
                        Some((data, terminal))
                    } else {
                        None
                    }
                };
                if let Some((data, terminal)) = next {
                    let ev = Event::default().data(data);
                    return Some((Ok::<Event, Infallible>(ev), (hub, idx + 1, terminal)));
                }
                if hub.done.load(Ordering::SeqCst) {
                    return None;
                }
                if tokio::time::Instant::now() >= deadline {
                    return None;
                }
                tokio::select! {
                    _ = hub.notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_millis(200)) => {}
                }
            }
        }),
    );

    Sse::new(frames)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

async fn ws_authorize(
    State(state): State<Arc<AppState>>,
    Path(run_id): Path<String>,
    headers: axum::http::HeaderMap,
) -> (axum::http::StatusCode, Json<Value>) {
    let principal = principal_from(&headers);
    match authorize_ws(&run_id, &principal, &state.registry) {
        Ok(subject) => (
            axum::http::StatusCode::OK,
            Json(json!({ "ok": true, "subject": subject })),
        ),
        Err(e) => (
            axum::http::StatusCode::from_u16(e.status)
                .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
            Json(json!({ "error": e.message })),
        ),
    }
}

#[allow(dead_code)]
fn _task_subject() -> &'static str {
    TASK_AGENT_INVOKE
}
