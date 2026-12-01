use crate::types::{Clearance, FieldDef, IndexManifest, Row, TrustLevel};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct QuerySliceReq {
    pub entity_filter: Option<String>,
    pub limit: usize,
}

#[derive(Debug, Clone)]
pub struct QuerySliceResp {
    pub adapter_id: String,
    pub rows: Vec<Row>,
    pub exec_ms: u128,
}

#[derive(Debug, Clone)]
pub enum AdapterBackend {
    /// Zero-copy live HTTP/REST internal debug API watcher (never stores raw data).
    HttpApi { url: String },
    /// In-place JSON stream/feed watcher (for local files or built-in proving grounds).
    JsonFeed { rows: Vec<Row> },
    /// Dormant enterprise connector (MySQL, Postgres, ClickHouse, Neo4j, BigQuery, SAP, Kafka, Redis).
    Dormant { kind: String, dsn_hint: String },
}

#[derive(Debug, Clone)]
pub struct RegisteredAdapter {
    pub manifest: IndexManifest,
    pub backend: AdapterBackend,
    pub active: bool,
}

impl RegisteredAdapter {
    pub async fn query_slice(&mut self, req: &QuerySliceReq) -> Result<QuerySliceResp, String> {
        let t0 = Instant::now();
        self.active = true;

        let rows = match &self.backend {
            AdapterBackend::HttpApi { url } => {
                let client = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(5))
                    .build()
                    .map_err(|e| e.to_string())?;
                let mut full_url = url.clone();
                if let Some(ref ent) = req.entity_filter {
                    let sep = if full_url.contains('?') { '&' } else { '?' };
                    full_url.push_str(&format!("{}entity={}", sep, ent));
                }
                let resp = client.get(&full_url).send().await.map_err(|e| e.to_string())?;
                let json: Value = resp.json().await.map_err(|e| e.to_string())?;
                let arr = match json {
                    Value::Array(a) => a,
                    Value::Object(mut o) => match o.remove("rows").or_else(|| o.remove("data")) {
                        Some(Value::Array(a)) => a,
                        _ => vec![Value::Object(o)],
                    },
                    _ => vec![],
                };
                arr.into_iter()
                    .filter_map(|v| v.as_object().map(|m| m.clone().into_iter().collect::<Row>()))
                    .filter(|r| matches_entity(r, req.entity_filter.as_deref()))
                    .take(req.limit)
                    .collect()
            }
            AdapterBackend::JsonFeed { rows } => rows
                .iter()
                .filter(|r| matches_entity(r, req.entity_filter.as_deref()))
                .take(req.limit)
                .cloned()
                .collect(),
            AdapterBackend::Dormant { kind, dsn_hint } => {
                return Err(format!(
                    "Connector '{}' ({}) is registered as dormant. Configure DSN ({}) or attach an API bridge to activate.",
                    self.manifest.adapter_id, kind, dsn_hint
                ));
            }
        };

        Ok(QuerySliceResp {
            adapter_id: self.manifest.adapter_id.clone(),
            rows,
            exec_ms: t0.elapsed().as_millis(),
        })
    }
}

fn matches_entity(row: &Row, filter: Option<&str>) -> bool {
    let Some(f) = filter else { return true };
    let f_low = f.to_lowercase();
    row.values().any(|v| match v {
        Value::String(s) => s.to_lowercase().contains(&f_low),
        Value::Number(n) => n.to_string() == f_low,
        _ => false,
    })
}

pub fn make_http_adapter(
    adapter_id: &str,
    url: &str,
    layer: u8,
    concepts: Vec<String>,
    fields: Vec<String>,
) -> RegisteredAdapter {
    RegisteredAdapter {
        manifest: IndexManifest {
            adapter_id: adapter_id.into(),
            kind: "api_bridge".into(),
            layer,
            parent_adapter: None,
            trust_level: TrustLevel::Internal,
            concepts,
            fields: fields
                .into_iter()
                .map(|name| FieldDef {
                    name,
                    data_type: "string".into(),
                    clearance: Clearance::Internal,
                })
                .collect(),
            supports_pushdown: vec!["filter".into()],
        },
        backend: AdapterBackend::HttpApi { url: url.into() },
        active: false,
    }
}

pub fn dormant_enterprise_adapters() -> HashMap<String, RegisteredAdapter> {
    let specs = [
        ("postgres_cdr", "postgres", "postgres://readonly@host:5432/cdr"),
        ("mysql_subs", "mysql", "mysql://readonly@host:3306/subs"),
        ("clickhouse_flows", "clickhouse", "http://host:8123"),
        ("neo4j_graph", "neo4j", "bolt://host:7687"),
        ("bigquery_dw", "bigquery", "bigquery://project/dataset"),
        ("kafka_stream", "kafka", "kafka://broker:9092/topic"),
        ("redis_cache", "redis", "redis://host:6379"),
        ("sap_erp", "sap", "https://sap.internal/odata/v2"),
    ];
    let mut map = HashMap::new();
    for (id, kind, dsn) in specs {
        map.insert(
            id.to_string(),
            RegisteredAdapter {
                manifest: IndexManifest {
                    adapter_id: id.into(),
                    kind: kind.into(),
                    layer: 7,
                    parent_adapter: None,
                    trust_level: TrustLevel::Verified,
                    concepts: vec![],
                    fields: vec![],
                    supports_pushdown: vec!["filter".into(), "aggregate".into()],
                },
                backend: AdapterBackend::Dormant {
                    kind: kind.into(),
                    dsn_hint: dsn.into(),
                },
                active: false,
            },
        );
    }
    map
}
