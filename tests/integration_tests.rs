use agentneo::gui::{build_router, SharedSupervisor};
use agentneo::supervisor::Supervisor;
use agentneo::types::{AgentResponse, Clearance, ReasoningMode};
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
            AgentResponse::Ok { proofs: p1, deviations: d1, dormant_nodes: dorm1, .. },
            AgentResponse::Ok { proofs: p2, deviations: d2, .. },
        ) => {
            assert!(!d1.is_empty(), "Expected OSI anomalies");
            assert!(d1.iter().any(|d| d.entity == "10.4.2.19" && d.layer == 7));
            assert!(d1.iter().any(|d| d.entity == "10.4.2.19" && d.layer == 4));
            assert!(d1.iter().any(|d| d.entity == "10.4.2.19" && d.layer == 2));
            assert!(dorm1.contains(&"sap_erp".to_string()), "Unrelated enterprise connectors must stay dormant");
            assert_eq!(serde_json::to_string(p1).unwrap(), serde_json::to_string(p2).unwrap(), "Proofs must be deterministic");
            assert_eq!(d1.len(), d2.len());
        }
        _ => panic!("Expected Ok responses, got {:?}", r1),
    }
}

#[tokio::test]
async fn test_logistics_space_time_same_core() {
    let mut sup = Supervisor::new(None);
    sup.set_active_profile("logistics_cdr").unwrap();

    let resp = sup.ask("s1", "Check delivery order anomalies", ReasoningMode::Anomaly, Clearance::Internal).await;
    match resp {
        AgentResponse::Ok { deviations, proofs, .. } => {
            assert!(deviations.iter().any(|d| d.entity == "ORD-102" && d.layer == 7));
            assert!(deviations.iter().any(|d| d.entity == "CUR-9" && d.layer == 3));
            assert!(proofs.iter().any(|p| p.conclusion.contains("Space-Time impossibility")));
        }
        other => panic!("Expected Ok, got {:?}", other),
    }
}

#[tokio::test]
async fn test_reject_clarify_and_clearance_enforcement() {
    let mut sup = Supervisor::new(None);
    let rej = sup.ask("s1", "sing me a poem about galaxies", ReasoningMode::Anomaly, Clearance::Internal).await;
    assert!(matches!(rej, AgentResponse::Reject { .. }));

    // Public clearance cannot access Internal-only fields
    let blocked = sup.ask("s2", "Check anomalies in network traffic", ReasoningMode::Anomaly, Clearance::Public).await;
    match blocked {
        AgentResponse::Ok { rows, .. } => assert!(rows.is_empty(), "Public clearance must not receive Internal rows"),
        other => panic!("Expected Ok with 0 rows, got {:?}", other),
    }
}

#[tokio::test]
async fn test_gui_server_and_live_http_api_bridge_end_to_end() {
    // 1. Start a mock company internal debug HTTP API
    let mock_api = Router::new().route(
        "/debug/events",
        get(|| async {
            Json(json!({
                "rows": [
                    { "entity": "svc-auth", "latency_ms": 12 },
                    { "entity": "svc-pay", "latency_ms": 15 },
                    { "entity": "svc-db", "latency_ms": 14 },
                    { "entity": "svc-gw", "latency_ms": 950 }
                ]
            }))
        }),
    );
    let api_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_addr = api_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(api_listener, mock_api).await.unwrap();
    });

    // 2. Start AgentNeo GUI + Control Plane server
    let sup: SharedSupervisor = Arc::new(Mutex::new(Supervisor::new(None)));
    let app = build_router(sup);
    let gui_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gui_addr = gui_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(gui_listener, app).await.unwrap();
    });

    let client = reqwest::Client::new();
    let base = format!("http://{}", gui_addr);

    // Verify GUI HTML is served
    let html = client.get(format!("{}/", base)).send().await.unwrap().text().await.unwrap();
    assert!(html.contains("AgentNeo"));
    assert!(html.contains("Connect Internal Debug API"));

    // Bind the live internal HTTP API via GUI endpoint
    let bind_resp = client
        .post(format!("{}/api/bindings", base))
        .json(&json!({
            "profile_id": "live_corp",
            "company_name": "Live Debug Corp",
            "adapter_id": "live_debug_api",
            "url": format!("http://{}/debug/events", api_addr),
            "layer": 7,
            "archetype": "baseline_envelope",
            "entity_field": "entity",
            "metric_or_state_field": "latency_ms"
        }))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(bind_resp["ok"], true);

    // Ask AgentNeo to watch the live HTTP API and detect anomalies
    let ask_resp = client
        .post(format!("{}/api/ask", base))
        .json(&json!({
            "question": "Check anomalies in traffic",
            "mode": "anomaly",
            "profile_id": "live_corp"
        }))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(ask_resp["status"], "ok");
    let devs = ask_resp["deviations"].as_array().unwrap();
    assert!(devs.iter().any(|d| d["entity"] == "svc-gw"), "Expected svc-gw spike from live HTTP API");

    // Verify WORM audit endpoint recorded the run
    let audit = client.get(format!("{}/api/audit", base)).send().await.unwrap().json::<serde_json::Value>().await.unwrap();
    assert!(!audit["entries"].as_array().unwrap().is_empty());
}
