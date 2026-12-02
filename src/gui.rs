use crate::adapters::{
    probe_http_endpoint, read_file_stream_rows, AdapterBackend, ApiAuthConfig, FileFormat,
    HttpApiConfig, SqlEngine,
};
use crate::auth::AuthRegistry;
use crate::supervisor::Supervisor;
use crate::types::{ArchetypeKind, Clearance, ReasoningMode};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;

pub type SharedSupervisor = Arc<Mutex<Supervisor>>;

#[derive(Clone)]
pub struct AppState {
    pub supervisor: SharedSupervisor,
    pub auth: Arc<Mutex<AuthRegistry>>,
}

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
pub struct ProbeReq {
    pub url: String,
    pub method: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub auth: Option<ApiAuthConfig>,
    pub tls_insecure_skip_verify: Option<bool>,
    pub response_path: Option<String>,
}

#[derive(Deserialize)]
pub struct ProbeFileReq {
    pub path: String,
    pub format: FileFormat,
}

#[derive(Deserialize)]
pub struct CustomBindingReq {
    pub profile_id: String,
    pub company_name: String,
    pub adapter_id: String,
    pub url: String,
    pub method: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub auth: Option<ApiAuthConfig>,
    pub tls_insecure_skip_verify: Option<bool>,
    pub response_path: Option<String>,
    pub entity_param: Option<String>,
    pub layer: u8,
    pub archetype: ArchetypeKind,
    pub entity_field: String,
    pub metric_or_state_field: String,
    pub tolerances: Option<HashMap<String, f64>>,
    pub allowed_states: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct FileBindingReq {
    pub profile_id: String,
    pub company_name: String,
    pub adapter_id: String,
    pub path: String,
    pub format: FileFormat,
    pub layer: u8,
    pub archetype: ArchetypeKind,
    pub entity_field: String,
    pub metric_or_state_field: String,
    pub tolerances: Option<HashMap<String, f64>>,
    pub allowed_states: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct StdioBindingReq {
    pub profile_id: String,
    pub company_name: String,
    pub adapter_id: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub layer: u8,
    pub archetype: ArchetypeKind,
    pub entity_field: String,
    pub metric_or_state_field: String,
    pub tolerances: Option<HashMap<String, f64>>,
    pub allowed_states: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct SqlBindingReq {
    pub profile_id: String,
    pub company_name: String,
    pub adapter_id: String,
    pub engine: SqlEngine,
    pub dsn: String,
    pub table: String,
    pub auth: Option<ApiAuthConfig>,
    pub tls_insecure_skip_verify: Option<bool>,
    pub layer: u8,
    pub archetype: ArchetypeKind,
    pub entity_field: String,
    pub metric_or_state_field: String,
    pub tolerances: Option<HashMap<String, f64>>,
    pub allowed_states: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub struct CreateSubAgentReq {
    pub name: String,
    pub role: String,
    pub profile_id: String,
    pub question: String,
    pub mode: Option<ReasoningMode>,
    pub max_steps: Option<u8>,
    pub auto_spawn_on_anomaly: Option<bool>,
    pub subprocess_cmd: Option<String>,
}

#[derive(Deserialize)]
pub struct SelectProfileReq {
    pub profile_id: String,
}

#[derive(Deserialize)]
pub struct ConfigureAuthReq {
    pub token: String,
    pub user_id: Option<String>,
    pub clearance: Option<Clearance>,
}

pub fn build_router(supervisor: SharedSupervisor) -> Router {
    build_router_with_auth(supervisor, AuthRegistry::default())
}

pub fn build_router_with_auth(supervisor: SharedSupervisor, auth: AuthRegistry) -> Router {
    let state = AppState {
        supervisor,
        auth: Arc::new(Mutex::new(auth)),
    };
    Router::new()
        .route("/", get(serve_ui))
        .route("/api/health", get(health))
        .route("/api/state", get(get_state))
        .route("/api/ask", post(ask))
        .route("/api/clarify", post(clarify))
        .route("/api/profile", post(select_profile))
        .route("/api/probe", post(probe_api))
        .route("/api/probe/file", post(probe_file))
        .route("/api/bindings", post(add_custom_binding))
        .route("/api/connectors/file", post(add_file_binding))
        .route("/api/connectors/stdio", post(add_stdio_binding))
        .route("/api/connectors/sql", post(add_sql_binding))
        .route("/api/subagents", get(list_subagents).post(create_subagent))
        .route("/api/subagents/:id/run", post(run_subagent))
        .route("/api/subagents/:id", delete(delete_subagent))
        .route("/api/audit", get(get_audit))
        .route("/api/misses", get(get_misses))
        .route("/api/auth/configure", post(configure_auth))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

fn unauthorized_response(msg: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": msg, "status": "unauthorized" })),
    )
        .into_response()
}

fn forbidden_response(msg: &str) -> Response {
    (StatusCode::FORBIDDEN, Json(json!({ "error": msg }))).into_response()
}

async fn serve_ui() -> Html<&'static str> {
    Html(include_str!("web_ui.html"))
}

async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok", "engine": "agentneo", "version": env!("CARGO_PKG_VERSION") }))
}

async fn configure_auth(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ConfigureAuthReq>,
) -> Response {
    let mut auth = st.auth.lock().await;
    if auth.enabled {
        match auth.authenticate(&headers) {
            Ok(p) if p.clearance == Clearance::Restricted => {}
            Ok(_) => return forbidden_response("Restricted clearance required to add API tokens"),
            Err((_, msg)) => return unauthorized_response(msg),
        }
    }
    if req.token.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Token must not be empty" }))).into_response();
    }
    let user_id = req.user_id.unwrap_or_else(|| "admin".into());
    let clearance = req.clearance.unwrap_or(Clearance::Restricted);
    auth.enable_token(req.token.trim().to_string(), user_id.clone(), clearance);
    Json(json!({ "ok": true, "auth_enabled": true, "user_id": user_id, "clearance": clearance })).into_response()
}

async fn get_state(State(st): State<AppState>, headers: HeaderMap) -> Response {
    let (auth_enabled, principal) = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => (auth.enabled, p),
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };

    let s = st.supervisor.lock().await;
    let mut profiles: Vec<_> = s.profiles.values().cloned().collect();
    profiles.sort_by(|a, b| a.profile_id.cmp(&b.profile_id));
    let mut adapters: Vec<_> = s
        .adapters
        .values()
        .map(|a| {
            let auth_mode = match &a.backend {
                AdapterBackend::HttpApi { cfg, .. } => cfg.auth.kind_label(),
                AdapterBackend::Sql { auth, .. } => auth.kind_label(),
                _ => "none",
            };
            json!({
                "adapter_id": a.manifest.adapter_id,
                "kind": a.manifest.kind,
                "dialect": a.manifest.dialect,
                "layer": a.manifest.layer,
                "trust_level": a.manifest.trust_level,
                "active": a.active,
                "auth_mode": auth_mode,
                "concepts": a.manifest.concepts,
            })
        })
        .collect();
    adapters.sort_by(|a, b| a["adapter_id"].as_str().cmp(&b["adapter_id"].as_str()));
    Json(json!({
        "auth_enabled": auth_enabled,
        "current_user": principal,
        "active_profile_id": s.active_profile_id,
        "profiles": profiles,
        "adapters": adapters,
        "subagent_count": s.subagents.specs.len(),
        "audit_count": s.audit_log.len(),
        "miss_count": s.miss_queue.len(),
    }))
    .into_response()
}

async fn ask(State(st): State<AppState>, headers: HeaderMap, Json(req): Json<AskReq>) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };

    let mut s = st.supervisor.lock().await;
    if let Some(ref pid) = req.profile_id {
        let _ = s.set_active_profile(pid);
    }
    let sid = req.session_id.unwrap_or_else(|| format!("web-{}", principal.user_id));
    let mode = req.mode.unwrap_or(ReasoningMode::Anomaly);
    let resp = s
        .ask_as(&principal.user_id, &sid, &req.question, mode, principal.clearance)
        .await;
    Json(resp).into_response()
}

async fn clarify(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ClarifyReq>,
) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };

    let mut s = st.supervisor.lock().await;
    let sid = req.session_id.unwrap_or_else(|| format!("web-{}", principal.user_id));
    let resp = s
        .clarify_as(&principal.user_id, &sid, &req.slot, &req.value, principal.clearance)
        .await;
    Json(resp).into_response()
}

async fn select_profile(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SelectProfileReq>,
) -> Response {
    {
        let auth = st.auth.lock().await;
        if let Err((_, msg)) = auth.authenticate(&headers) {
            return unauthorized_response(msg);
        }
    }
    let mut s = st.supervisor.lock().await;
    match s.set_active_profile(&req.profile_id) {
        Ok(()) => Json(json!({ "ok": true, "active_profile_id": s.active_profile_id })).into_response(),
        Err(e) => Json(json!({ "ok": false, "error": e })).into_response(),
    }
}

async fn probe_api(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ProbeReq>,
) -> Response {
    {
        let auth = st.auth.lock().await;
        if let Err((_, msg)) = auth.authenticate(&headers) {
            return unauthorized_response(msg);
        }
    }
    let cfg = HttpApiConfig {
        url: req.url,
        method: req.method.unwrap_or_else(|| "GET".into()),
        headers: req.headers.unwrap_or_default(),
        auth: req.auth.unwrap_or_default(),
        tls_insecure_skip_verify: req.tls_insecure_skip_verify.unwrap_or(false),
        response_path: req.response_path,
        entity_param: None,
    };
    match probe_http_endpoint(&cfg).await {
        Ok((fields, row_count, latency_ms)) => Json(json!({
            "ok": true,
            "fields": fields,
            "row_count": row_count,
            "latency_ms": latency_ms
        }))
        .into_response(),
        Err(e) => Json(json!({ "ok": false, "error": e })).into_response(),
    }
}

async fn probe_file(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ProbeFileReq>,
) -> Response {
    {
        let auth = st.auth.lock().await;
        if let Err((_, msg)) = auth.authenticate(&headers) {
            return unauthorized_response(msg);
        }
    }
    match read_file_stream_rows(&req.path, req.format, 200) {
        Ok(rows) => {
            let mut fields: Vec<String> = rows
                .first()
                .map(|r| r.keys().cloned().collect())
                .unwrap_or_default();
            fields.sort();
            Json(json!({ "ok": true, "fields": fields, "row_count": rows.len() })).into_response()
        }
        Err(e) => Json(json!({ "ok": false, "error": e })).into_response(),
    }
}

async fn add_custom_binding(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CustomBindingReq>,
) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };
    if principal.clearance < Clearance::Internal {
        return forbidden_response("Internal or Restricted clearance required to bind connectors");
    }

    let mut s = st.supervisor.lock().await;
    let cfg = HttpApiConfig {
        url: req.url,
        method: req.method.unwrap_or_else(|| "GET".into()),
        headers: req.headers.unwrap_or_default(),
        auth: req.auth.unwrap_or_default(),
        tls_insecure_skip_verify: req.tls_insecure_skip_verify.unwrap_or(false),
        response_path: req.response_path,
        entity_param: req.entity_param,
    };
    s.register_custom_api_binding(
        &req.profile_id,
        &req.company_name,
        &req.adapter_id,
        cfg,
        req.layer,
        req.archetype,
        &req.entity_field,
        &req.metric_or_state_field,
        req.tolerances.unwrap_or_default(),
        req.allowed_states.unwrap_or_default(),
    );
    Json(json!({ "ok": true, "active_profile_id": s.active_profile_id })).into_response()
}

async fn add_file_binding(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FileBindingReq>,
) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };
    if principal.clearance < Clearance::Internal {
        return forbidden_response("Internal or Restricted clearance required to bind connectors");
    }

    let mut s = st.supervisor.lock().await;
    s.register_file_binding(
        &req.profile_id,
        &req.company_name,
        &req.adapter_id,
        req.path,
        req.format,
        req.layer,
        req.archetype,
        &req.entity_field,
        &req.metric_or_state_field,
        req.tolerances.unwrap_or_default(),
        req.allowed_states.unwrap_or_default(),
    );
    Json(json!({ "ok": true, "active_profile_id": s.active_profile_id })).into_response()
}

async fn add_stdio_binding(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<StdioBindingReq>,
) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };
    if principal.clearance < Clearance::Restricted {
        return forbidden_response("Restricted clearance required to register subprocess adapters");
    }

    let mut s = st.supervisor.lock().await;
    s.register_stdio_binding(
        &req.profile_id,
        &req.company_name,
        &req.adapter_id,
        req.command,
        req.args,
        req.layer,
        req.archetype,
        &req.entity_field,
        &req.metric_or_state_field,
        req.tolerances.unwrap_or_default(),
        req.allowed_states.unwrap_or_default(),
    );
    Json(json!({ "ok": true, "active_profile_id": s.active_profile_id })).into_response()
}

async fn add_sql_binding(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SqlBindingReq>,
) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };
    if principal.clearance < Clearance::Internal {
        return forbidden_response("Internal or Restricted clearance required to bind SQL connectors");
    }

    let mut s = st.supervisor.lock().await;
    s.register_sql_binding(
        &req.profile_id,
        &req.company_name,
        &req.adapter_id,
        req.engine,
        req.dsn,
        req.table,
        req.auth.unwrap_or_default(),
        req.tls_insecure_skip_verify.unwrap_or(false),
        req.layer,
        req.archetype,
        &req.entity_field,
        &req.metric_or_state_field,
        req.tolerances.unwrap_or_default(),
        req.allowed_states.unwrap_or_default(),
    );
    Json(json!({ "ok": true, "active_profile_id": s.active_profile_id })).into_response()
}

async fn list_subagents(State(st): State<AppState>, headers: HeaderMap) -> Response {
    {
        let auth = st.auth.lock().await;
        if let Err((_, msg)) = auth.authenticate(&headers) {
            return unauthorized_response(msg);
        }
    }
    let s = st.supervisor.lock().await;
    let specs: Vec<_> = s.subagents.specs.values().cloned().collect();
    Json(json!({ "subagents": specs, "reports": s.subagents.reports })).into_response()
}

async fn create_subagent(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateSubAgentReq>,
) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };
    if principal.clearance < Clearance::Internal {
        return forbidden_response("Internal or Restricted clearance required to create sub-agents");
    }
    if req.subprocess_cmd.as_ref().is_some_and(|c| !c.trim().is_empty())
        && principal.clearance < Clearance::Restricted
    {
        return forbidden_response("Restricted clearance required for subprocess sub-agents");
    }

    let mut s = st.supervisor.lock().await;
    let spec = s.subagents.create(
        req.name,
        req.role,
        req.profile_id,
        req.question,
        req.mode.unwrap_or(ReasoningMode::Anomaly),
        req.max_steps.unwrap_or(4),
        principal.clearance,
        req.auto_spawn_on_anomaly.unwrap_or(false),
        req.subprocess_cmd,
    );
    Json(json!({ "ok": true, "subagent": spec })).into_response()
}

async fn run_subagent(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let principal = {
        let auth = st.auth.lock().await;
        match auth.authenticate(&headers) {
            Ok(p) => p,
            Err((_, msg)) => return unauthorized_response(msg),
        }
    };

    let mut s = st.supervisor.lock().await;
    match s.run_subagent(&id, &principal.user_id).await {
        Ok(report) => Json(json!({ "ok": true, "report": report })).into_response(),
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "ok": false, "error": e }))).into_response(),
    }
}

async fn delete_subagent(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    {
        let auth = st.auth.lock().await;
        if let Err((_, msg)) = auth.authenticate(&headers) {
            return unauthorized_response(msg);
        }
    }
    let mut s = st.supervisor.lock().await;
    let removed = s.subagents.remove(&id);
    Json(json!({ "ok": removed })).into_response()
}

async fn get_audit(State(st): State<AppState>, headers: HeaderMap) -> Response {
    {
        let auth = st.auth.lock().await;
        if let Err((_, msg)) = auth.authenticate(&headers) {
            return unauthorized_response(msg);
        }
    }
    let s = st.supervisor.lock().await;
    Json(json!({ "entries": s.audit_log })).into_response()
}

async fn get_misses(State(st): State<AppState>, headers: HeaderMap) -> Response {
    {
        let auth = st.auth.lock().await;
        if let Err((_, msg)) = auth.authenticate(&headers) {
            return unauthorized_response(msg);
        }
    }
    let s = st.supervisor.lock().await;
    Json(json!({ "misses": s.miss_queue })).into_response()
}
