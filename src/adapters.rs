use crate::types::{Clearance, FieldDef, IndexManifest, Row, TrustLevel};
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpApiConfig {
    pub url: String,
    pub method: String,
    pub headers: HashMap<String, String>,
    pub response_path: Option<String>,
    pub entity_param: Option<String>,
}

#[derive(Debug, Clone)]
pub enum AdapterBackend {
    /// Zero-copy live HTTP/REST internal debug API watcher (customizable URL, port, headers, method, JSON path).
    HttpApi(HttpApiConfig),
    /// In-place JSON stream/feed watcher.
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

fn extract_rows_by_path(json: Value, path: Option<&str>) -> Vec<Row> {
    let target = if let Some(p) = path.filter(|s| !s.trim().is_empty()) {
        let mut cur = &json;
        for seg in p.split('.') {
            cur = match cur.get(seg) {
                Some(v) => v,
                None => return vec![],
            };
        }
        cur.clone()
    } else {
        match json {
            Value::Array(a) => Value::Array(a),
            Value::Object(mut o) => o
                .remove("rows")
                .or_else(|| o.remove("data"))
                .or_else(|| o.remove("items"))
                .unwrap_or(Value::Object(o)),
            other => other,
        }
    };

    match target {
        Value::Array(arr) => arr
            .into_iter()
            .filter_map(|v| v.as_object().map(|m| m.clone().into_iter().collect::<Row>()))
            .collect(),
        Value::Object(obj) => vec![obj.into_iter().collect()],
        _ => vec![],
    }
}

pub async fn probe_http_endpoint(cfg: &HttpApiConfig) -> Result<(Vec<String>, usize, u128), String> {
    let t0 = Instant::now();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = if cfg.method.eq_ignore_ascii_case("POST") {
        client.post(&cfg.url)
    } else {
        client.get(&cfg.url)
    };
    for (k, v) in &cfg.headers {
        req = req.header(k, v);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let rows = extract_rows_by_path(json, cfg.response_path.as_deref());
    let mut fields = Vec::new();
    if let Some(first) = rows.first() {
        fields = first.keys().cloned().collect();
        fields.sort();
    }
    Ok((fields, rows.len(), t0.elapsed().as_millis()))
}

impl RegisteredAdapter {
    pub async fn query_slice(&mut self, req: &QuerySliceReq) -> Result<QuerySliceResp, String> {
        let t0 = Instant::now();
        self.active = true;

        let rows = match &self.backend {
            AdapterBackend::HttpApi(cfg) => {
                let client = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(5))
                    .build()
                    .map_err(|e| e.to_string())?;
                let mut full_url = cfg.url.clone();
                if let Some(ref ent) = req.entity_filter {
                    let param = cfg.entity_param.as_deref().unwrap_or("entity");
                    let sep = if full_url.contains('?') { '&' } else { '?' };
                    full_url.push_str(&format!("{}{}={}", sep, param, ent));
                }
                let mut http_req = if cfg.method.eq_ignore_ascii_case("POST") {
                    client.post(&full_url).json(&serde_json::json!({
                        "entity": req.entity_filter,
                        "limit": req.limit
                    }))
                } else {
                    client.get(&full_url)
                };
                for (k, v) in &cfg.headers {
                    http_req = http_req.header(k, v);
                }
                let resp = http_req.send().await.map_err(|e| e.to_string())?;
                let json: Value = resp.json().await.map_err(|e| e.to_string())?;
                extract_rows_by_path(json, cfg.response_path.as_deref())
                    .into_iter()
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
                    "Connector '{}' ({}) is dormant. Configure DSN ({}) or bind an internal API.",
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
    cfg: HttpApiConfig,
    layer: u8,
    concepts: Vec<String>,
    fields: Vec<String>,
) -> RegisteredAdapter {
    RegisteredAdapter {
        manifest: IndexManifest {
            adapter_id: adapter_id.into(),
            kind: "api_bridge".into(),
            dialect: "api_bridge".into(),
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
        backend: AdapterBackend::HttpApi(cfg),
        active: false,
    }
}

pub fn dormant_enterprise_adapters() -> HashMap<String, RegisteredAdapter> {
    let specs = [
        ("postgres_cdr", "postgres", "postgres", "postgres://readonly@host:5432/cdr"),
        ("mysql_subs", "mysql", "mysql", "mysql://readonly@host:3306/subs"),
        ("clickhouse_flows", "clickhouse", "clickhouse", "http://host:8123"),
        ("neo4j_graph", "neo4j", "cypher", "bolt://host:7687"),
        ("bigquery_dw", "bigquery", "bigquery", "bigquery://project/dataset"),
        ("kafka_stream", "kafka", "kafka", "kafka://broker:9092/topic"),
        ("redis_cache", "redis", "redis", "redis://host:6379"),
        ("sap_erp", "sap", "odata", "https://sap.internal/odata/v2"),
    ];
    let mut map = HashMap::new();
    for (id, kind, dialect, dsn) in specs {
        map.insert(
            id.to_string(),
            RegisteredAdapter {
                manifest: IndexManifest {
                    adapter_id: id.into(),
                    kind: kind.into(),
                    dialect: dialect.into(),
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
