use crate::adapters::{AdapterBackend, RegisteredAdapter};
use crate::types::{
    ArchetypeBinding, ArchetypeKind, Clearance, CompanyBindingProfile, DrillDownLink, FieldDef,
    GazetteerCandidate, IndexManifest, RenderMode, Row, TrustLevel,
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
    vec![
        network_osi_profile(),
        logistics_profile(),
        telecom_cdr_profile(),
        ecommerce_erp_profile(),
    ]
}

pub fn builtin_gazetteer() -> Vec<GazetteerCandidate> {
    vec![
        GazetteerCandidate {
            value: "NORTH".into(),
            column: "cells.region".into(),
            kind: "region".into(),
            base_score: 1.0,
            compat: vec!["*".into()],
        },
        GazetteerCandidate {
            value: "NORTH".into(),
            column: "cells.zone".into(),
            kind: "zone".into(),
            base_score: 1.0,
            compat: vec!["*".into()],
        },
        GazetteerCandidate {
            value: "9810011223".into(),
            column: "cdr.msisdn".into(),
            kind: "phone".into(),
            base_score: 1.0,
            compat: vec!["*".into()],
        },
    ]
}

pub fn network_osi_profile() -> CompanyBindingProfile {
    let mut aliases = HashMap::new();
    aliases.insert("NETWORK".into(), vec!["packet".into(), "traffic".into(), "tcp".into(), "http".into(), "subnet".into(), "network".into()]);
    aliases.insert("ANOMALY_SCAN".into(), vec!["drop".into(), "retransmit".into(), "latency".into(), "spike".into()]);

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
        company_name: "NetLab Packet & OSI Debug".into(),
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
        default_render: RenderMode::Table,
    }
}

pub fn logistics_profile() -> CompanyBindingProfile {
    let mut aliases = HashMap::new();
    aliases.insert("LOGISTICS".into(), vec!["order".into(), "delivery".into(), "courier".into(), "rider".into(), "dispatch".into()]);

    let mut ord_roles = HashMap::new();
    ord_roles.insert("entity".into(), "order_id".into());
    ord_roles.insert("state".into(), "stage".into());
    ord_roles.insert("duration_ms".into(), "prep_ms".into());
    let mut ord_tol = HashMap::new();
    ord_tol.insert("max_duration_ms".into(), 900000.0);

    let mut gps_roles = HashMap::new();
    gps_roles.insert("entity".into(), "courier_id".into());
    gps_roles.insert("distance_km".into(), "distance_km".into());
    gps_roles.insert("delta_min".into(), "delta_min".into());
    let mut gps_tol = HashMap::new();
    gps_tol.insert("max_speed_kmh".into(), 90.0);

    CompanyBindingProfile {
        profile_id: "logistics_cdr".into(),
        company_name: "SwiftDispatch (Uber/Swiggy/Zomato)".into(),
        domain: "Logistics & Courier Space-Time".into(),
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
        default_render: RenderMode::Map,
    }
}

pub fn telecom_cdr_profile() -> CompanyBindingProfile {
    let mut aliases = HashMap::new();
    aliases.insert("TELECOM".into(), vec!["call".into(), "tower".into(), "msisdn".into(), "cdr".into(), "sim".into(), "north".into()]);

    let mut cdr_roles = HashMap::new();
    cdr_roles.insert("entity".into(), "msisdn".into());
    cdr_roles.insert("flow_in".into(), "switch_sec".into());
    cdr_roles.insert("flow_out".into(), "billed_sec".into());
    let mut cdr_tol = HashMap::new();
    cdr_tol.insert("max_loss_pct".into(), 3.0);

    let mut tower_roles = HashMap::new();
    tower_roles.insert("entity".into(), "msisdn".into());
    tower_roles.insert("distance_km".into(), "distance_km".into());
    tower_roles.insert("delta_min".into(), "delta_min".into());
    let mut tower_tol = HashMap::new();
    tower_tol.insert("max_speed_kmh".into(), 120.0);

    CompanyBindingProfile {
        profile_id: "telecom_cdr".into(),
        company_name: "Telecom CDR & Tower Forensics".into(),
        domain: "Telecom CDR / Lawful Audit".into(),
        lexicon_aliases: aliases,
        archetypes: vec![
            ArchetypeBinding {
                archetype: ArchetypeKind::FlowConservation,
                layer: 7,
                adapter_id: "cdr_switch_api".into(),
                role_map: cdr_roles,
                tolerances: cdr_tol,
                allowed_states: vec![],
            },
            ArchetypeBinding {
                archetype: ArchetypeKind::SpaceTimeContinuity,
                layer: 3,
                adapter_id: "cell_tower_geo".into(),
                role_map: tower_roles,
                tolerances: tower_tol,
                allowed_states: vec![],
            },
        ],
        drill_down_links: vec![
            DrillDownLink { from_layer: 7, to_layer: 3, to_adapter: "cell_tower_geo".into(), join_key: "msisdn".into() },
        ],
        default_render: RenderMode::Map,
    }
}

pub fn ecommerce_erp_profile() -> CompanyBindingProfile {
    let mut aliases = HashMap::new();
    aliases.insert("ERP".into(), vec!["invoice".into(), "payment".into(), "warehouse".into(), "inventory".into(), "amazon".into(), "erp".into()]);

    let mut pay_roles = HashMap::new();
    pay_roles.insert("entity".into(), "acct_id".into());
    pay_roles.insert("flow_in".into(), "charged_amt".into());
    pay_roles.insert("flow_out".into(), "fulfilled_amt".into());
    let mut pay_tol = HashMap::new();
    pay_tol.insert("max_loss_pct".into(), 1.0);

    let mut inv_roles = HashMap::new();
    inv_roles.insert("entity".into(), "acct_id".into());
    inv_roles.insert("state".into(), "erp_state".into());
    inv_roles.insert("duration_ms".into(), "settle_ms".into());
    let mut inv_tol = HashMap::new();
    inv_tol.insert("max_duration_ms".into(), 86400000.0);

    CompanyBindingProfile {
        profile_id: "ecommerce_erp".into(),
        company_name: "OmniCommerce / SAP ERP Ledger".into(),
        domain: "E-Commerce Fulfillment & ERP".into(),
        lexicon_aliases: aliases,
        archetypes: vec![
            ArchetypeBinding {
                archetype: ArchetypeKind::FlowConservation,
                layer: 7,
                adapter_id: "erp_payment_ledger".into(),
                role_map: pay_roles,
                tolerances: pay_tol,
                allowed_states: vec![],
            },
            ArchetypeBinding {
                archetype: ArchetypeKind::StateLifecycle,
                layer: 5,
                adapter_id: "warehouse_pick_api".into(),
                role_map: inv_roles,
                tolerances: inv_tol,
                allowed_states: vec!["RESERVED".into(), "PICKED".into(), "SHIPPED".into(), "SETTLED".into()],
            },
        ],
        drill_down_links: vec![
            DrillDownLink { from_layer: 7, to_layer: 5, to_adapter: "warehouse_pick_api".into(), join_key: "acct_id".into() },
        ],
        default_render: RenderMode::Chart,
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
                dialect: "api_bridge".into(),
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
                dialect: "api_bridge".into(),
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
                dialect: "api_bridge".into(),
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
                dialect: "postgres".into(),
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
                dialect: "clickhouse".into(),
                layer: 3,
                parent_adapter: Some("dispatch_order_api".into()),
                trust_level: TrustLevel::Verified,
                concepts: vec!["gps".into(), "courier".into(), "speed".into()],
                fields: fields(&["courier_id", "distance_km", "delta_min", "lat", "lon", "gps_note"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("courier_id", json!("CUR-7")), ("distance_km", json!(4.2)), ("delta_min", json!(12.0)), ("lat", json!(22.5726)), ("lon", json!(88.3639)), ("gps_note", json!("normal city route"))]),
                    row(vec![("courier_id", json!("CUR-9")), ("distance_km", json!(42.0)), ("delta_min", json!(5.0)), ("lat", json!(26.7271)), ("lon", json!(88.3953)), ("gps_note", json!("GPS spoof / impossible jump"))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "cdr_switch_api".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "cdr_switch_api".into(),
                kind: "sql".into(),
                dialect: "postgres".into(),
                layer: 7,
                parent_adapter: None,
                trust_level: TrustLevel::Verified,
                concepts: vec!["cdr".into(), "msisdn".into(), "call".into()],
                fields: fields(&["msisdn", "region", "switch_sec", "billed_sec"], Clearance::Internal),
                supports_pushdown: vec!["filter".into(), "aggregate".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("msisdn", json!("9810011223")), ("region", json!("NORTH")), ("switch_sec", json!(1200)), ("billed_sec", json!(1195))]),
                    row(vec![("msisdn", json!("9810099999")), ("region", json!("NORTH")), ("switch_sec", json!(3600)), ("billed_sec", json!(1400))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "cell_tower_geo".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "cell_tower_geo".into(),
                kind: "sql".into(),
                dialect: "bigquery".into(),
                layer: 3,
                parent_adapter: Some("cdr_switch_api".into()),
                trust_level: TrustLevel::Verified,
                concepts: vec!["tower".into(), "cell_id".into(), "lat".into(), "lon".into()],
                fields: fields(&["msisdn", "tower_id", "zone", "lat", "lon", "distance_km", "delta_min"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("msisdn", json!("9810011223")), ("tower_id", json!("TWR-KOL-01")), ("zone", json!("NORTH")), ("lat", json!(22.5726)), ("lon", json!(88.3639)), ("distance_km", json!(2.5)), ("delta_min", json!(15.0))]),
                    row(vec![("msisdn", json!("9810099999")), ("tower_id", json!("TWR-SLG-09")), ("zone", json!("NORTH")), ("lat", json!(26.7271)), ("lon", json!(88.3953)), ("distance_km", json!(560.0)), ("delta_min", json!(4.0))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "erp_payment_ledger".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "erp_payment_ledger".into(),
                kind: "sql".into(),
                dialect: "mysql".into(),
                layer: 7,
                parent_adapter: None,
                trust_level: TrustLevel::Verified,
                concepts: vec!["payment".into(), "invoice".into(), "ledger".into()],
                fields: fields(&["acct_id", "charged_amt", "fulfilled_amt"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("acct_id", json!("ACC-501")), ("charged_amt", json!(1000)), ("fulfilled_amt", json!(1000))]),
                    row(vec![("acct_id", json!("ACC-502")), ("charged_amt", json!(5000)), ("fulfilled_amt", json!(3200))]),
                ],
            },
            active: false,
        },
    );

    map.insert(
        "warehouse_pick_api".into(),
        RegisteredAdapter {
            manifest: IndexManifest {
                adapter_id: "warehouse_pick_api".into(),
                kind: "api_bridge".into(),
                dialect: "api_bridge".into(),
                layer: 5,
                parent_adapter: Some("erp_payment_ledger".into()),
                trust_level: TrustLevel::Verified,
                concepts: vec!["warehouse".into(), "inventory".into()],
                fields: fields(&["acct_id", "warehouse_id", "erp_state", "settle_ms"], Clearance::Internal),
                supports_pushdown: vec!["filter".into()],
            },
            backend: AdapterBackend::JsonFeed {
                rows: vec![
                    row(vec![("acct_id", json!("ACC-501")), ("warehouse_id", json!("WH-BLR-1")), ("erp_state", json!("SETTLED")), ("settle_ms", json!(45000))]),
                    row(vec![("acct_id", json!("ACC-502")), ("warehouse_id", json!("WH-DEL-3")), ("erp_state", json!("HOLD_MISMATCH")), ("settle_ms", json!(120000000))]),
                ],
            },
            active: false,
        },
    );

    map
}
