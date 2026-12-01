use agentneo::gui::{build_router, SharedSupervisor};
use agentneo::nlu::parse_time;
use agentneo::supervisor::Supervisor;
use agentneo::types::{AgentResponse, Clearance, ReasoningMode, RenderMode};
use axum::{routing::get, Json, Router};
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
