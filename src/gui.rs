use crate::supervisor::Supervisor;
use crate::types::{ArchetypeKind, Clearance, ReasoningMode};
use axum::{
    extract::State,
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;

pub type SharedSupervisor = Arc<Mutex<Supervisor>>;

#[derive(Deserialize)]
pub struct AskReq {
    pub question: String,
    pub session_id: Option<String>,
    pub mode: Option<ReasoningMode>,
    pub profile_id: Option<String>,
}

#[derive(Deserialize)]
pub struct ClarifyReq {
    pub session_id: Option<String>,
    pub slot: String,
    pub value: String,
}

#[derive(Deserialize)]
pub struct CustomBindingReq {
    pub profile_id: String,
    pub company_name: String,
    pub adapter_id: String,
    pub url: String,
    pub layer: u8,
    pub archetype: ArchetypeKind,
    pub entity_field: String,
    pub metric_or_state_field: String,
}

#[derive(Deserialize)]
pub struct SelectProfileReq {
    pub profile_id: String,
}

pub fn build_router(state: SharedSupervisor) -> Router {
    Router::new()
        .route("/", get(serve_ui))
        .route("/api/health", get(health))
        .route("/api/state", get(get_state))
        .route("/api/ask", post(ask))
        .route("/api/clarify", post(clarify))
        .route("/api/profile", post(select_profile))
        .route("/api/bindings", post(add_custom_binding))
        .route("/api/audit", get(get_audit))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn serve_ui() -> Html<&'static str> {
    Html(include_str!("web_ui.html"))
}

async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok", "engine": "agentneo", "version": env!("CARGO_PKG_VERSION") }))
}

async fn get_state(State(sup): State<SharedSupervisor>) -> impl IntoResponse {
    let s = sup.lock().await;
    let profiles: Vec<_> = s.profiles.values().cloned().collect();
    let adapters: Vec<_> = s
        .adapters
        .values()
        .map(|a| {
            json!({
                "adapter_id": a.manifest.adapter_id,
                "kind": a.manifest.kind,
                "layer": a.manifest.layer,
                "trust_level": a.manifest.trust_level,
                "active": a.active,
                "concepts": a.manifest.concepts,
            })
        })
        .collect();
    Json(json!({
        "active_profile_id": s.active_profile_id,
        "profiles": profiles,
        "adapters": adapters,
        "audit_count": s.audit_log.len(),
    }))
}

async fn ask(State(sup): State<SharedSupervisor>, Json(req): Json<AskReq>) -> impl IntoResponse {
    let mut s = sup.lock().await;
    if let Some(ref pid) = req.profile_id {
        let _ = s.set_active_profile(pid);
    }
    let sid = req.session_id.unwrap_or_else(|| "web-default".into());
    let mode = req.mode.unwrap_or(ReasoningMode::Anomaly);
    let resp = s.ask(&sid, &req.question, mode, Clearance::Internal).await;
    Json(resp)
}

async fn clarify(State(sup): State<SharedSupervisor>, Json(req): Json<ClarifyReq>) -> impl IntoResponse {
    let mut s = sup.lock().await;
    let sid = req.session_id.unwrap_or_else(|| "web-default".into());
    let resp = s.clarify(&sid, &req.slot, &req.value, Clearance::Internal).await;
    Json(resp)
}

async fn select_profile(
    State(sup): State<SharedSupervisor>,
    Json(req): Json<SelectProfileReq>,
) -> impl IntoResponse {
    let mut s = sup.lock().await;
    match s.set_active_profile(&req.profile_id) {
        Ok(()) => Json(json!({ "ok": true, "active_profile_id": s.active_profile_id })),
        Err(e) => Json(json!({ "ok": false, "error": e })),
    }
}

async fn add_custom_binding(
    State(sup): State<SharedSupervisor>,
    Json(req): Json<CustomBindingReq>,
) -> impl IntoResponse {
    let mut s = sup.lock().await;
    s.register_custom_api_binding(
        &req.profile_id,
        &req.company_name,
        &req.adapter_id,
        &req.url,
        req.layer,
        req.archetype,
        &req.entity_field,
        &req.metric_or_state_field,
    );
    Json(json!({ "ok": true, "active_profile_id": s.active_profile_id }))
}

async fn get_audit(State(sup): State<SharedSupervisor>) -> impl IntoResponse {
    let s = sup.lock().await;
    Json(json!({ "entries": s.audit_log }))
}
