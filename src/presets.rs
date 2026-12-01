use crate::adapters::{AdapterBackend, RegisteredAdapter};
use crate::types::{
    ArchetypeBinding, ArchetypeKind, Clearance, CompanyBindingProfile, DrillDownLink, FieldDef,
    IndexManifest, Row, TrustLevel,
};
use serde_json::json;
use std::collections::HashMap;

fn row(pairs: Vec<(&str, serde_json::Value)>) -> Row {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

fn fields(names: &[&str], clearance: Clearance) -> Vec<FieldDef> {
    names
        .iter()
        .map(|n| FieldDef {
            name: (*n).into(),
            data_type: "string".into(),
            clearance,
        })
        .collect()
}

pub fn builtin_profiles() -> Vec<CompanyBindingProfile> {
    vec![network_osi_profile(), logistics_cdr_profile()]
}

pub fn network_osi_profile() -> CompanyBindingProfile {
    let mut aliases = HashMap::new();
    aliases.insert("NETWORK".into(), vec!["packet".into(), "packets".into(), "traffic".into(), "tcp".into(), "http".into(), "subnet".into(), "network".into()]);
    aliases.insert("ANOMALY_SCAN".into(), vec!["drop".into(), "drops".into(), "retransmit".into(), "latency".into(), "spike".into()]);

    let mut l7_roles = HashMap::new();
    l7_roles.insert("entity".into(), "src_ip".into());
    l7_roles.insert("metric".into(), "latency_ms".into());
    let mut l7_tol = HashMap::new();
    l7_tol.insert("mad_k".into(), 3.0);

    let mut l4_roles = HashMap::new();
    l4_roles.insert("entity".into(), "src_ip".into());
    l4_roles.insert("state".into(), "tcp_state".into());
    l4_roles.insert("duration_ms".into(), "rtt_ms".into());
    let mut l4_tol = HashMap::new();
    l4_tol.insert("max_duration_ms".into(), 250.0);

    let mut l2_roles = HashMap::new();
    l2_roles.insert("entity".into(), "src_ip".into());
    l2_roles.insert("flow_in".into(), "frames_sent".into());
    l2_roles.insert("flow_out".into(), "frames_acked".into());
    let mut l2_tol = HashMap::new();
    l2_tol.insert("max_loss_pct".into(), 2.0);

    CompanyBindingProfile {
        profile_id: "network_osi".into(),
        company_name: "NetLab Packet & OSI Debug Corp".into(),
        domain: "Network Traffic / OSI L7-L4-L2".into(),
        lexicon_aliases: aliases,
        archetypes: vec![
            ArchetypeBinding {
                archetype: ArchetypeKind::BaselineEnvelope,
                layer: 7,
                adapter_id: "osi_l7_http_debug".into(),
                role_map: l7_roles,
                tolerances: l7_tol,
                allowed_states: vec![],
            },
            ArchetypeBinding {
                archetype: ArchetypeKind::StateLifecycle,
                layer: 4,
                adapter_id: "osi_l4_tcp_debug".into(),
                role_map: l4_roles,
                tolerances: l4_tol,
                allowed_states: vec!["ESTABLISHED".into(), "ACK".into(), "FIN_ACK".into()],
            },
            ArchetypeBinding {
                archetype: ArchetypeKind::FlowConservation,
                layer: 2,
                adapter_id: "osi_l2_eth_debug".into(),
                role_map: l2_roles,
                tolerances: l2_tol,
                allowed_states: vec![],
            },
        ],
        drill_down_links: vec![
            DrillDownLink { from_layer: 7, to_layer: 4, to_adapter: "osi_l4_tcp_debug".into(), join_key: "src_ip".into() },
            DrillDownLink { from_layer: 4, to_layer: 2, to_adapter: "osi_l2_eth_debug".into(), join_key: "src_ip".into() },
        ],
    }
}

pub fn logistics_cdr_profile() -> CompanyBindingProfile {
    let mut aliases = HashMap::new();
    aliases.insert("LOGISTICS".into(), vec!["order".into(), "orders".into(), "delivery".into(), "courier".into(), "rider".into(), "dispatch".into()]);
    aliases.insert("TELECOM".into(), vec!["call".into(), "calls".into(), "tower".into(), "msisdn".into()]);

    let mut ord_roles = HashMap::new();
    ord_roles.insert("entity".into(), "order_id".into());
    ord_roles.insert("state".into(), "stage".into());
    ord_roles.insert("duration_ms".into(), "prep_ms".into());
    let mut ord_tol = HashMap::new();
    ord_tol.insert("max_duration_ms".into(), 900000.0); // 15 min prep SLA

    let mut gps_roles = HashMap::new();
    gps_roles.insert("entity".into(), "courier_id".into());
    gps_roles.insert("distance_km".into(), "distance_km".into());
    gps_roles.insert("delta_min".into(), "delta_min".into());
    let mut gps_tol = HashMap::new();
    gps_tol.insert("max_speed_kmh".into(), 90.0);

    CompanyBindingProfile {
        profile_id: "logistics_cdr".into(),
        company_name: "SwiftDispatch / Telecom Ops".into(),
        domain: "Logistics & Mobility Space-Time".into(),
        lexicon_aliases: aliases,
        archetypes: vec![
            ArchetypeBinding {
                archetype: ArchetypeKind::StateLifecycle,
                layer: 7,
                adapter_id: "dispatch_order_api".into(),
                role_map: ord_roles,
                tolerances: ord_tol,
                allowed_states: vec!["PLACED".into(), "PACKED".into(), "DISPATCHED".into(), "DELIVERED".into()],
            },
            ArchetypeBinding {
                archetype: ArchetypeKind::SpaceTimeContinuity,
                layer: 3,
                adapter_id: "courier_gps_stream".into(),
                role_map: gps_roles,
                tolerances: gps_tol,
                allowed_states: vec![],
            },
        ],
        drill_down_links: vec![
            DrillDownLink { from_layer: 7, to_layer: 3, to_adapter: "courier_gps_stream".into(), join_key: "courier_id".into() },
        ],
    }
}

pub fn builtin_adapters() -> HashMap<String, RegisteredAdapter> {
    let mut map = HashMap::new();

    map.insert(
        "osi_l7_http_debug".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "osi_l7_http_debug".into(),
                kind: "api_bridge".into(),
                layer: 7,
                parent_adapter: None,
                trust_level: TrustLevel::Verified,
                concepts: vec!["http".into(), "latency".into(), "src_ip".into()],
                fields: fields(&["src_ip", "endpoint", "status_code", "latency_ms"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("src_ip", json!("10.4.2.10")), ("endpoint", json!("/api/v1/health")), ("status_code", json!(200)), ("latency_ms", json!(18))]),
                    row(vec![("src_ip", json!("10.4.2.11")), ("endpoint", json!("/api/v1/orders")), ("status_code", json!(200)), ("latency_ms", json!(22))]),
                    row(vec![("src_ip", json!("10.4.2.12")), ("endpoint", json!("/api/v1/orders")), ("status_code", json!(200)), ("latency_ms", json!(25))]),
                    row(vec![("src_ip", json!("10.4.2.19")), ("endpoint", json!("/api/v1/checkout")), ("status_code", json!(504)), ("latency_ms", json!(1420))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "osi_l4_tcp_debug".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "osi_l4_tcp_debug".into(),
                kind: "api_bridge".into(),
                layer: 4,
                parent_adapter: Some("osi_l7_http_debug".into()),
                trust_level: TrustLevel::Verified,
                concepts: vec!["tcp".into(), "rtt".into(), "src_ip".into()],
                fields: fields(&["src_ip", "dst_port", "tcp_state", "rtt_ms"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("src_ip", json!("10.4.2.10")), ("dst_port", json!(443)), ("tcp_state", json!("ESTABLISHED")), ("rtt_ms", json!(14))]),
                    row(vec![("src_ip", json!("10.4.2.19")), ("dst_port", json!(445)), ("tcp_state", json!("SYN_RETRANSMIT")), ("rtt_ms", json!(890))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "osi_l2_eth_debug".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "osi_l2_eth_debug".into(),
                kind: "api_bridge".into(),
                layer: 2,
                parent_adapter: Some("osi_l4_tcp_debug".into()),
                trust_level: TrustLevel::Verified,
                concepts: vec!["ethernet".into(), "crc".into(), "frames".into()],
                fields: fields(&["src_ip", "nic", "frames_sent", "frames_acked", "crc_errors"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("src_ip", json!("10.4.2.10")), ("nic", json!("eth0")), ("frames_sent", json!(10000)), ("frames_acked", json!(9995)), ("crc_errors", json!(0))]),
                    row(vec![("src_ip", json!("10.4.2.19")), ("nic", json!("eth1")), ("frames_sent", json!(10000)), ("frames_acked", json!(8200)), ("crc_errors", json!(1800))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "dispatch_order_api".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "dispatch_order_api".into(),
                kind: "api_bridge".into(),
                layer: 7,
                parent_adapter: None,
                trust_level: TrustLevel::Verified,
                concepts: vec!["order".into(), "delivery".into(), "sla".into()],
                fields: fields(&["order_id", "courier_id", "stage", "prep_ms"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("order_id", json!("ORD-101")), ("courier_id", json!("CUR-7")), ("stage", json!("DELIVERED")), ("prep_ms", json!(420000))]),
                    row(vec![("order_id", json!("ORD-102")), ("courier_id", json!("CUR-9")), ("stage", json!("STUCK_AT_HUB")), ("prep_ms", json!(1650000))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "courier_gps_stream".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "courier_gps_stream".into(),
                kind: "stream".into(),
                layer: 3,
                parent_adapter: Some("dispatch_order_api".into()),
                trust_level: TrustLevel::Verified,
                concepts: vec!["gps".into(), "courier".into(), "speed".into()],
                fields: fields(&["courier_id", "distance_km", "delta_min", "gps_note"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("courier_id", json!("CUR-7")), ("distance_km", json!(4.2)), ("delta_min", json!(12.0)), ("gps_note", json!("normal city route"))]),
                    row(vec![("courier_id", json!("CUR-9")), ("distance_km", json!(42.0)), ("delta_min", json!(5.0)), ("gps_note", json!("GPS spoof / impossible jump"))]),
                ],
            },
            active: false,
        },
    );

    map
}
