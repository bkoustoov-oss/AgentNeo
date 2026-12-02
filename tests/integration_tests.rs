use agentneo::adapters::extract_rows_by_path;
use agentneo::auth::AuthRegistry;
use agentneo::gui::{build_router, build_router_with_auth, SharedSupervisor};
use agentneo::nlu::{lemmatize, parse_time};
use agentneo::supervisor::Supervisor;
use agentneo::types::{AgentResponse, Clearance, ReasoningMode, RenderMode};
use axum::{http::HeaderMap, http::StatusCode, routing::{get, post}, Json, Router};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Mutex;

#[tokio::test]
async fn test_network_osi_cross_layer_anomaly_and_determinism() {
    let mut sup = Supervisor::new(None);
    sup.set_active_profile("network_osi").unwrap();

    let r1 = sup.ask("s1", "Check anomalies in network traffic", ReasoningMode::Anomaly, Clearance::Internal).await;
    let r2 = sup.ask("s2", "Check anomalies in network traffic", ReasoningMode::Anomaly, Clearance::Internal).await;

    match (&r1, &r2) {
        (
            AgentResponse::Ok { proofs: p1, deviations: d1, dormant_nodes: dorm1, sql_emitted, .. },
            AgentResponse::Ok { proofs: p2, deviations: d2, .. },
        ) => {
            assert!(!d1.is_empty(), "Expected OSI anomalies");
            assert!(d1.iter().any(|d| d.entity == "10.4.2.19" && d.layer == 7));
            assert!(d1.iter().any(|d| d.entity == "10.4.2.19" && d.layer == 4));
            assert!(d1.iter().any(|d| d.entity == "10.4.2.19" && d.layer == 2));
            assert!(dorm1.contains(&"sap_erp".to_string()));
            assert!(!sql_emitted.is_empty());
            assert_eq!(serde_json::to_string(p1).unwrap(), serde_json::to_string(p2).unwrap());
            assert_eq!(d1.len(), d2.len());
        }
        _ => panic!("Expected Ok responses, got {:?}", r1),
    }
}

#[tokio::test]
async fn test_logistics_telecom_and_ecommerce_erp_same_core() {
    let mut sup = Supervisor::new(None);

    // Logistics + Map render cue
    sup.set_active_profile("logistics_cdr").unwrap();
    let log_resp = sup.ask("s1", "Check delivery order anomalies on a map", ReasoningMode::Anomaly, Clearance::Internal).await;
    match log_resp {
        AgentResponse::Ok { deviations, render_mode, render_payload, .. } => {
            assert_eq!(render_mode, RenderMode::Map);
            assert_eq!(render_payload["kind"], "geojson_markers");
            assert!(deviations.iter().any(|d| d.entity == "ORD-102" && d.layer == 7));
            assert!(deviations.iter().any(|d| d.entity == "CUR-9" && d.layer == 3));
        }
        other => panic!("Expected Logistics Ok, got {:?}", other),
    }

    // Telecom CDR (FlowConservation + SpaceTime)
    sup.set_active_profile("telecom_cdr").unwrap();
    let tel_resp = sup.ask("s1", "Check anomalies for telecom cdr", ReasoningMode::Anomaly, Clearance::Internal).await;
    match tel_resp {
        AgentResponse::Ok { deviations, .. } => {
            assert!(deviations.iter().any(|d| d.entity == "9810099999" && d.layer == 7));
            assert!(deviations.iter().any(|d| d.entity == "9810099999" && d.layer == 3));
        }
        other => panic!("Expected Telecom Ok, got {:?}", other),
    }

    // E-Commerce / SAP ERP (FlowConservation + StateLifecycle)
    sup.set_active_profile("ecommerce_erp").unwrap();
    let erp_resp = sup.ask("s1", "Check warehouse and payment anomalies", ReasoningMode::Anomaly, Clearance::Internal).await;
    match erp_resp {
        AgentResponse::Ok { deviations, .. } => {
            assert!(deviations.iter().any(|d| d.entity == "ACC-502" && d.layer == 7));
            assert!(deviations.iter().any(|d| d.entity == "ACC-502" && d.layer == 5));
        }
        other => panic!("Expected ERP Ok, got {:?}", other),
    }
}

#[tokio::test]
async fn test_time_grammar_gazetteer_tie_clarify_and_miss_queue() {
    assert!(parse_time("between 2026-12-01 and 2026-12-02").is_some());
    assert!(parse_time("since 2026-11-01").is_some());
    assert!(parse_time("yesterday").is_some());
    assert!(parse_time("last quarter").is_some());

    let mut sup = Supervisor::new(None);
    sup.set_active_profile("telecom_cdr").unwrap();

    // Ambiguous gazetteer value "NORTH" (region vs zone) -> Clarify
    let clar = sup.ask("sess-gaz", "Audit NORTH telecom", ReasoningMode::Audit, Clearance::Internal).await;
    match clar {
        AgentResponse::Clarify { options, .. } => {
            assert!(options.len() >= 2);
            let resolved = sup.clarify("sess-gaz", &options[0].slot, &options[0].value, Clearance::Internal).await;
            assert!(matches!(resolved, AgentResponse::Ok { .. }));
        }
        other => panic!("Expected Clarify for NORTH tie, got {:?}", other),
    }

    // Out-of-scope -> Reject + recorded in miss_queue
    let rej = sup.ask("sess-gaz", "sing me a poem about galaxies", ReasoningMode::Anomaly, Clearance::Internal).await;
    assert!(matches!(rej, AgentResponse::Reject { .. }));
    assert!(sup.miss_queue.iter().any(|m| m.kind == "reject"));
}

#[tokio::test]
async fn test_gui_server_probe_and_custom_http_api_bridge() {
    let mock_api = Router::new().route(
        "/debug/events",
        get(|| async {
            Json(json!({
                "data": {
                    "items": [
                        { "entity": "svc-auth", "latency_ms": 12 },
                        { "entity": "svc-pay", "latency_ms": 15 },
                        { "entity": "svc-db", "latency_ms": 14 },
                        { "entity": "svc-gw", "latency_ms": 950 }
                    ]
                }
            }))
        }),
    );
    let api_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_addr = api_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(api_listener, mock_api).await.unwrap();
    });

    let sup: SharedSupervisor = Arc::new(Mutex::new(Supervisor::new(None)));
    let app = build_router(sup);
    let gui_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gui_addr = gui_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(gui_listener, app).await.unwrap();
    });

    let client = reqwest::Client::new();
    let base = format!("http://{}", gui_addr);
    let target_url = format!("http://{}/debug/events", api_addr);

    // 1. Probe custom endpoint with nested JSON path
    let probe = client
        .post(format!("{}/api/probe", base))
        .json(&json!({ "url": target_url, "method": "GET", "response_path": "data.items" }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(probe["ok"], true);
    assert_eq!(probe["row_count"], 4);

    // 2. Bind custom endpoint
    let bind = client
        .post(format!("{}/api/bindings", base))
        .json(&json!({
            "profile_id": "live_corp",
            "company_name": "Live Debug Corp",
            "adapter_id": "live_debug_api",
            "url": target_url,
            "method": "GET",
            "response_path": "data.items",
            "layer": 7,
            "archetype": "baseline_envelope",
            "entity_field": "entity",
            "metric_or_state_field": "latency_ms"
        }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(bind["ok"], true);

    // 3. Query & verify anomaly detected
    let ask_resp = client
        .post(format!("{}/api/ask", base))
        .json(&json!({ "question": "Check anomalies in traffic", "mode": "anomaly", "profile_id": "live_corp" }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(ask_resp["status"], "ok");
    assert!(ask_resp["deviations"].as_array().unwrap().iter().any(|d| d["entity"] == "svc-gw"));
}

#[tokio::test]
async fn test_outbound_company_api_auth_and_inbound_user_rbac() {
    // 1. Mock corporate API enforcing OAuth2 client credentials + Bearer token
    let corp_api = Router::new()
        .route(
            "/oauth/token",
            post(|| async {
                Json(json!({ "access_token": "corp-jwt-secret-999", "expires_in": 3600 }))
            }),
        )
        .route(
            "/debug/protected",
            get(|headers: HeaderMap| async move {
                let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
                if auth == "Bearer corp-jwt-secret-999" {
                    (
                        StatusCode::OK,
                        Json(json!({
                            "rows": [
                                { "entity": "core-1", "latency_ms": 10 },
                                { "entity": "core-2", "latency_ms": 12 },
                                { "entity": "core-3", "latency_ms": 11 },
                                { "entity": "core-bad", "latency_ms": 880 }
                            ]
                        })),
                    )
                } else {
                    (StatusCode::UNAUTHORIZED, Json(json!({ "error": "missing bearer" })))
                }
            }),
        )
        .route(
            "/debug/apikey",
            get(|headers: HeaderMap| async move {
                let key = headers.get("x-corp-key").and_then(|v| v.to_str().ok()).unwrap_or("");
                if key == "secret-api-key-123" {
                    (StatusCode::OK, Json(json!({ "rows": [{ "entity": "db-1", "latency_ms": 5 }] })))
                } else {
                    (StatusCode::UNAUTHORIZED, Json(json!({ "error": "missing x-corp-key" })))
                }
            }),
        );

    let corp_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let corp_addr = corp_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(corp_listener, corp_api).await.unwrap();
    });

    // 2. Start AgentNeo with inbound role-based API tokens
    let auth = AuthRegistry::from_env_and_args(
        None,
        vec![
            "tok_viewer:bob:public".into(),
            "tok_admin:alice:restricted".into(),
        ],
    );
    let sup: SharedSupervisor = Arc::new(Mutex::new(Supervisor::new(None)));
    let app = build_router_with_auth(sup, auth);
    let gui_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gui_addr = gui_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(gui_listener, app).await.unwrap();
    });

    let client = reqwest::Client::new();
    let base = format!("http://{}", gui_addr);

    // Unauthenticated caller must get 401
    let unauth = client.get(format!("{}/api/state", base)).send().await.unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Public viewer ('bob') gets 403 when trying to bind an external API
    let bob_bind = client
        .post(format!("{}/api/bindings", base))
        .header("X-AgentNeo-Key", "tok_viewer")
        .json(&json!({
            "profile_id": "x", "company_name": "x", "adapter_id": "x",
            "url": "http://127.0.0.1:1", "layer": 7, "archetype": "baseline_envelope",
            "entity_field": "entity", "metric_or_state_field": "latency_ms"
        }))
        .send().await.unwrap();
    assert_eq!(bob_bind.status(), StatusCode::FORBIDDEN);

    // Admin ('alice') probes OAuth2-protected company API & binds it
    let probe = client
        .post(format!("{}/api/probe", base))
        .header("Authorization", "Bearer tok_admin")
        .json(&json!({
            "url": format!("http://{}/debug/protected", corp_addr),
            "method": "GET",
            "auth": {
                "auth_type": "oauth2_client_credentials",
                "token_url": format!("http://{}/oauth/token", corp_addr),
                "client_id": "neo-client",
                "client_secret": "neo-secret-xyz"
            }
        }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(probe["ok"], true);
    assert_eq!(probe["row_count"], 4);

    // Probe API-Key protected endpoint
    let probe_key = client
        .post(format!("{}/api/probe", base))
        .header("X-AgentNeo-Key", "tok_admin")
        .json(&json!({
            "url": format!("http://{}/debug/apikey", corp_addr),
            "auth": {
                "auth_type": "api_key_header",
                "header_name": "X-Corp-Key",
                "api_key": "secret-api-key-123"
            }
        }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(probe_key["ok"], true);

    // Bind OAuth2 endpoint & run anomaly detection
    client
        .post(format!("{}/api/bindings", base))
        .header("Authorization", "Bearer tok_admin")
        .json(&json!({
            "profile_id": "corp_oauth",
            "company_name": "Secured Corp",
            "adapter_id": "corp_protected_api",
            "url": format!("http://{}/debug/protected", corp_addr),
            "auth": {
                "auth_type": "oauth2_client_credentials",
                "token_url": format!("http://{}/oauth/token", corp_addr),
                "client_id": "neo-client",
                "client_secret": "neo-secret-xyz"
            },
            "layer": 7,
            "archetype": "baseline_envelope",
            "entity_field": "entity",
            "metric_or_state_field": "latency_ms"
        }))
        .send().await.unwrap();

    // Verify /api/state redacts outbound secrets (never returns neo-secret-xyz)
    let state_txt = client
        .get(format!("{}/api/state", base))
        .header("X-AgentNeo-Key", "tok_admin")
        .send().await.unwrap().text().await.unwrap();
    assert!(!state_txt.contains("neo-secret-xyz"));
    assert!(state_txt.contains("oauth2_client_credentials"));

    // Ask as alice -> anomaly detected on core-bad, actor recorded in audit
    let ask_resp = client
        .post(format!("{}/api/ask", base))
        .header("X-AgentNeo-Key", "tok_admin")
        .json(&json!({ "question": "Check anomalies in traffic", "mode": "anomaly", "profile_id": "corp_oauth" }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert!(ask_resp["deviations"].as_array().unwrap().iter().any(|d| d["entity"] == "core-bad"));

    let audit = client
        .get(format!("{}/api/audit", base))
        .header("X-AgentNeo-Key", "tok_admin")
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(audit["entries"][0]["actor_id"], "alice");
}

#[tokio::test]
async fn test_bug_report_regressions_all_six() {
    // Bug 1: Lemmatizer accuracy
    assert_eq!(lemmatize("classes"), "class");
    assert_eq!(lemmatize("running"), "run");
    assert_eq!(lemmatize("dropped"), "drop");
    assert_eq!(lemmatize("queries"), "query");
    assert_eq!(lemmatize("boxes"), "box");

    // Bug 4: Natural time phrasing
    assert!(parse_time("past week").is_some());
    assert!(parse_time("last 3 days").is_some());
    assert!(parse_time("last 30m").is_some());
    assert!(parse_time("past 2 hours").is_some());
    assert!(parse_time("in december 2026").is_some());

    // Bug 5: extract_rows_by_path wrapper & error objects
    let wrapped = json!({ "results": [{ "id": 1 }, { "id": 2 }] });
    assert_eq!(extract_rows_by_path(wrapped, None).len(), 2);
    let custom_arr = json!({ "packets": [{ "ip": "1.2.3.4" }] });
    assert_eq!(extract_rows_by_path(custom_arr, None).len(), 1);
    let err_obj = json!({ "error": "not found", "code": 404 });
    assert_eq!(extract_rows_by_path(err_obj, None).len(), 0);

    // Bug 6: Case-insensitive Bearer token parsing
    let auth = AuthRegistry::from_env_and_args(Some("sec-tok".into()), vec![]);
    let mut headers = HeaderMap::new();
    headers.insert("authorization", "BEARER sec-tok".parse().unwrap());
    assert_eq!(auth.authenticate(&headers).unwrap().user_id, "admin");
    headers.insert("authorization", "BeArEr sec-tok".parse().unwrap());
    assert_eq!(auth.authenticate(&headers).unwrap().user_id, "admin");

    // Bug 2 & 3: HttpApi entities populate known_entities() & no duplicate visited_adapters
    let mock_api = Router::new().route(
        "/events",
        get(|| async {
            Json(json!({
                "events": [
                    { "entity": "edge-node-alpha", "latency_ms": 12 },
                    { "entity": "edge-node-beta", "latency_ms": 14 },
                    { "entity": "edge-node-gamma", "latency_ms": 11 },
                    { "entity": "edge-node-spike", "latency_ms": 999 }
                ]
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, mock_api).await.unwrap(); });

    let mut sup = Supervisor::new(None);
    sup.register_custom_api_binding(
        "http_test",
        "HTTP Test",
        "http_node",
        agentneo::adapters::HttpApiConfig {
            url: format!("http://{}/events", addr),
            method: "GET".into(),
            headers: Default::default(),
            auth: agentneo::adapters::ApiAuthConfig::None,
            tls_insecure_skip_verify: false,
            response_path: None,
            entity_param: None,
        },
        7,
        agentneo::types::ArchetypeKind::BaselineEnvelope,
        "entity",
        "latency_ms",
        Default::default(),
        vec![],
    );
    let _ = sup.ask("s1", "Check anomalies", ReasoningMode::Anomaly, Clearance::Internal).await;
    // Now edge-node-spike must be in known_entities even though it came from HttpApi!
    let follow = sup.ask("s1", "Audit edge-node-spike", ReasoningMode::Audit, Clearance::Internal).await;
    match follow {
        AgentResponse::Ok { rows, routed_nodes, .. } => {
            assert_eq!(rows.len(), 1);
            assert_eq!(routed_nodes, vec!["http_node".to_string()]);
        }
        other => panic!("Expected Ok for HttpApi follow-up entity, got {:?}", other),
    }
}

#[tokio::test]
async fn test_v5_deductive_logic_file_stdio_connectors_and_subagents() {
    // 1. v5.3 Logical Engine: OSI 3-layer stack deduces L2 Root Cause & suppresses 2 upstream symptoms
    let mut sup = Supervisor::new(None);
    sup.set_active_profile("network_osi").unwrap();
    let resp = sup.ask("s-logic", "Check anomalies in network traffic", ReasoningMode::Anomaly, Clearance::Internal).await;
    match resp {
        AgentResponse::Ok { root_causes, suppressed_symptoms_count, .. } => {
            assert_eq!(suppressed_symptoms_count, 2);
            let rc = root_causes.iter().find(|r| r.entity == "10.4.2.19").expect("expected root cause");
            assert_eq!(rc.root_layer, 2);
            assert_eq!(rc.rule_id, "HORN_CAUSAL_STACK_3_LAYER");
            assert!(rc.causal_path.contains("L2(osi_l2_eth_debug) -> L4(osi_l4_tcp_debug) -> L7(osi_l7_http_debug)"));
            assert_eq!(rc.derived_symptoms.len(), 2);
        }
        other => panic!("Expected Ok, got {:?}", other),
    }

    // 2. Start GUI server with Restricted token to test FileStream, StdioSubprocess, and Sub-Agents APIs
    let auth = AuthRegistry::from_env_and_args(Some("v5-admin".into()), vec!["tok_pub:bob:public".into()]);
    let shared: SharedSupervisor = Arc::new(Mutex::new(Supervisor::new(None)));
    let app = build_router_with_auth(shared, auth);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });

    let client = reqwest::Client::new();
    let base = format!("http://{}", addr);

    // 2a. v5.2 FileStream CSV probe + bind + anomaly query
    let csv_path = std::env::temp_dir().join("agentneo_test_v5.csv");
    std::fs::write(&csv_path, "service,latency_ms\napi-a,10\napi-b,12\napi-c,11\napi-bad,920\n").unwrap();
    let csv_str = csv_path.to_string_lossy().to_string();

    let probe_f = client
        .post(format!("{}/api/probe/file", base))
        .header("X-AgentNeo-Key", "v5-admin")
        .json(&json!({ "path": csv_str, "format": "csv" }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(probe_f["ok"], true);
    assert_eq!(probe_f["row_count"], 4);

    let bind_f = client
        .post(format!("{}/api/connectors/file", base))
        .header("X-AgentNeo-Key", "v5-admin")
        .json(&json!({
            "profile_id": "csv_ops",
            "company_name": "CSV Ops",
            "adapter_id": "csv_stream",
            "path": csv_str,
            "format": "csv",
            "layer": 7,
            "archetype": "baseline_envelope",
            "entity_field": "service",
            "metric_or_state_field": "latency_ms"
        }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(bind_f["ok"], true);

    let ask_csv = client
        .post(format!("{}/api/ask", base))
        .header("X-AgentNeo-Key", "v5-admin")
        .json(&json!({ "question": "Check anomalies in traffic", "profile_id": "csv_ops" }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert!(ask_csv["deviations"].as_array().unwrap().iter().any(|d| d["entity"] == "api-bad"));
    let _ = std::fs::remove_file(&csv_path);

    // 2b. v5.2 StdioSubprocess adapter using Node.js speaking protocol/adapter_protocol.json
    let node_script = "process.stdin.once('data',()=>{console.log(JSON.stringify({rows:[{entity:'n1',latency_ms:5},{entity:'n2',latency_ms:6},{entity:'n3',latency_ms:7},{entity:'n-spike',latency_ms:777}]}))})";
    let bind_stdio = client
        .post(format!("{}/api/connectors/stdio", base))
        .header("X-AgentNeo-Key", "v5-admin")
        .json(&json!({
            "profile_id": "stdio_ops",
            "company_name": "Stdio Subprocess Ops",
            "adapter_id": "node_stdio",
            "command": "node",
            "args": ["-e", node_script],
            "layer": 7,
            "archetype": "baseline_envelope",
            "entity_field": "entity",
            "metric_or_state_field": "latency_ms"
        }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(bind_stdio["ok"], true);

    let ask_stdio = client
        .post(format!("{}/api/ask", base))
        .header("X-AgentNeo-Key", "v5-admin")
        .json(&json!({ "question": "Check anomalies", "profile_id": "stdio_ops" }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert!(ask_stdio["deviations"].as_array().unwrap().iter().any(|d| d["entity"] == "n-spike"));

    // 3. v5.4 Sub-Agents: Public user blocked (403); admin creates, runs, lists, deletes
    let pub_sa = client
        .post(format!("{}/api/subagents", base))
        .header("X-AgentNeo-Key", "tok_pub")
        .json(&json!({ "name": "x", "role": "x", "profile_id": "network_osi", "question": "Check anomalies" }))
        .send().await.unwrap();
    assert_eq!(pub_sa.status(), StatusCode::FORBIDDEN);

    let created = client
        .post(format!("{}/api/subagents", base))
        .header("X-AgentNeo-Key", "v5-admin")
        .json(&json!({
            "name": "OSI Watchdog",
            "role": "Root-Cause Investigator",
            "profile_id": "network_osi",
            "question": "Check anomalies in network traffic",
            "mode": "anomaly"
        }))
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    let sa_id = created["subagent"]["id"].as_str().unwrap().to_string();

    let ran = client
        .post(format!("{}/api/subagents/{}/run", base, sa_id))
        .header("X-AgentNeo-Key", "v5-admin")
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(ran["ok"], true);
    assert!(ran["report"]["root_causes_count"].as_u64().unwrap() >= 1);

    let deleted = client
        .delete(format!("{}/api/subagents/{}", base, sa_id))
        .header("X-AgentNeo-Key", "v5-admin")
        .send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert_eq!(deleted["ok"], true);
}
