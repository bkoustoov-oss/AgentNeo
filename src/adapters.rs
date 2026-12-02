use crate::types::{Clearance, FieldDef, IndexManifest, Row, TrustLevel};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::process::Command;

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

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(tag = "auth_type", rename_all = "snake_case")]
pub enum ApiAuthConfig {
    #[default]
    None,
    Bearer {
        token: String,
    },
    ApiKeyHeader {
        header_name: String,
        api_key: String,
    },
    Basic {
        username: String,
        password: String,
    },
    QueryParam {
        param_name: String,
        api_key: String,
    },
    #[serde(rename = "oauth2_client_credentials")]
    OAuth2ClientCredentials {
        token_url: String,
        client_id: String,
        client_secret: String,
        #[serde(default)]
        scope: Option<String>,
    },
}

impl ApiAuthConfig {
    pub fn kind_label(&self) -> &'static str {
        match self {
            ApiAuthConfig::None => "none",
            ApiAuthConfig::Bearer { .. } => "bearer",
            ApiAuthConfig::ApiKeyHeader { .. } => "api_key_header",
            ApiAuthConfig::Basic { .. } => "basic",
            ApiAuthConfig::QueryParam { .. } => "query_param",
            ApiAuthConfig::OAuth2ClientCredentials { .. } => "oauth2_client_credentials",
        }
    }
}

impl std::fmt::Debug for ApiAuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ApiAuthConfig({})", self.kind_label())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpApiConfig {
    pub url: String,
    pub method: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub auth: ApiAuthConfig,
    #[serde(default)]
    pub tls_insecure_skip_verify: bool,
    pub response_path: Option<String>,
    pub entity_param: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFormat {
    Csv,
    Jsonl,
    Json,
    Syslog,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SqlEngine {
    ClickhouseHttp,
    Sqlite,
    Postgres,
    Mysql,
}

#[derive(Debug, Clone)]
pub enum AdapterBackend {
    /// Zero-copy live HTTP/REST internal debug API watcher.
    HttpApi {
        cfg: HttpApiConfig,
        cached_oauth_token: Option<(String, Instant)>,
    },
    /// In-place JSON stream/feed watcher (built-in presets).
    JsonFeed { rows: Vec<Row> },
    /// Live local file/stream watcher (CSV, JSONL/NDJSON, JSON, Syslog) — read in-place, never stored.
    FileStream { path: String, format: FileFormat },
    /// External subprocess adapter speaking protocol/adapter_protocol.json (Python, Go, Node, Erlang, etc.).
    StdioSubprocess { command: String, args: Vec<String> },
    /// Safe SELECT-only SQL / ClickHouse HTTP connector.
    Sql {
        engine: SqlEngine,
        dsn: String,
        table: String,
        auth: ApiAuthConfig,
        tls_insecure: bool,
    },
    /// Dormant enterprise connector (requires DSN/adapter binding to activate).
    Dormant { kind: String, dsn_hint: String },
}

#[derive(Debug, Clone)]
pub struct RegisteredAdapter {
    pub manifest: IndexManifest,
    pub backend: AdapterBackend,
    pub active: bool,
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn build_http_client(insecure: bool) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .danger_accept_invalid_certs(insecure)
        .build()
        .map_err(|e| e.to_string())
}

async fn resolve_auth_and_apply(
    client: &reqwest::Client,
    cfg: &HttpApiConfig,
    cached_oauth: &mut Option<(String, Instant)>,
    mut full_url: String,
    is_post: bool,
    post_body: Option<Value>,
) -> Result<reqwest::RequestBuilder, String> {
    if let ApiAuthConfig::QueryParam { param_name, api_key } = &cfg.auth {
        let sep = if full_url.contains('?') { '&' } else { '?' };
        full_url.push_str(&format!("{}{}={}", sep, param_name, api_key));
    }

    let mut req = if is_post {
        let b = client.post(&full_url);
        if let Some(body) = post_body {
            b.json(&body)
        } else {
            b
        }
    } else {
        client.get(&full_url)
    };

    for (k, v) in &cfg.headers {
        req = req.header(k, v);
    }

    match &cfg.auth {
        ApiAuthConfig::None | ApiAuthConfig::QueryParam { .. } => {}
        ApiAuthConfig::Bearer { token } => {
            req = req.header("Authorization", format!("Bearer {}", token));
        }
        ApiAuthConfig::ApiKeyHeader { header_name, api_key } => {
            req = req.header(header_name, api_key);
        }
        ApiAuthConfig::Basic { username, password } => {
            let creds = encode_base64(format!("{}:{}", username, password).as_bytes());
            req = req.header("Authorization", format!("Basic {}", creds));
        }
        ApiAuthConfig::OAuth2ClientCredentials {
            token_url,
            client_id,
            client_secret,
            scope,
        } => {
            let valid_cached = cached_oauth
                .as_ref()
                .filter(|(_, exp)| Instant::now() < *exp)
                .map(|(t, _)| t.clone());
            let access_token = if let Some(t) = valid_cached {
                t
            } else {
                let mut form = vec![
                    ("grant_type", "client_credentials".to_string()),
                    ("client_id", client_id.clone()),
                    ("client_secret", client_secret.clone()),
                ];
                if let Some(sc) = scope.as_ref().filter(|s| !s.trim().is_empty()) {
                    form.push(("scope", sc.clone()));
                }
                let tok_resp = client
                    .post(token_url)
                    .form(&form)
                    .send()
                    .await
                    .map_err(|e| format!("OAuth2 token error: {}", e))?;
                if !tok_resp.status().is_success() {
                    return Err(format!("OAuth2 token endpoint returned HTTP {}", tok_resp.status()));
                }
                let tok_json: Value = tok_resp.json().await.map_err(|e| e.to_string())?;
                let tok = tok_json["access_token"]
                    .as_str()
                    .ok_or_else(|| "OAuth2 response missing 'access_token'".to_string())?
                    .to_string();
                let ttl = tok_json["expires_in"].as_u64().unwrap_or(300).saturating_sub(30);
                *cached_oauth = Some((tok.clone(), Instant::now() + Duration::from_secs(ttl)));
                tok
            };
            req = req.header("Authorization", format!("Bearer {}", access_token));
        }
    }

    Ok(req)
}

pub fn extract_rows_by_path(json: Value, path: Option<&str>) -> Vec<Row> {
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
            Value::Object(mut o) => {
                let common_keys = ["rows", "data", "items", "results", "records", "events", "logs", "entries"];
                let mut found = None;
                for k in common_keys {
                    if let Some(v) = o.remove(k) {
                        found = Some(v);
                        break;
                    }
                }
                if let Some(v) = found {
                    v
                } else if let Some(arr_key) = o.iter().find(|(_, v)| v.is_array()).map(|(k, _)| k.clone()) {
                    o.remove(&arr_key).unwrap()
                } else if o.contains_key("error") && o.len() <= 3 {
                    return vec![];
                } else {
                    Value::Object(o)
                }
            }
            other => other,
        }
    };

    match target {
        Value::Array(arr) => arr
            .into_iter()
            .filter_map(|v| v.as_object().map(|m| m.clone().into_iter().collect::<Row>()))
            .collect(),
        Value::Object(obj) => {
            if obj.is_empty() {
                vec![]
            } else {
                vec![obj.into_iter().collect()]
            }
        }
        _ => vec![],
    }
}

fn parse_scalar(s: &str) -> Value {
    let t = s.trim().trim_matches('"');
    if let Ok(i) = t.parse::<i64>() {
        Value::Number(i.into())
    } else if let Ok(f) = t.parse::<f64>() {
        serde_json::Number::from_f64(f).map(Value::Number).unwrap_or_else(|| Value::String(t.into()))
    } else if t.eq_ignore_ascii_case("true") {
        Value::Bool(true)
    } else if t.eq_ignore_ascii_case("false") {
        Value::Bool(false)
    } else {
        Value::String(t.to_string())
    }
}

pub fn read_file_stream_rows(path: &str, format: FileFormat, limit: usize) -> Result<Vec<Row>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Cannot open '{}': {}", path, e))?;
    let reader = BufReader::new(file);

    match format {
        FileFormat::Json => {
            let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let val: Value = serde_json::from_str(&content).map_err(|e| e.to_string())?;
            Ok(extract_rows_by_path(val, None).into_iter().take(limit).collect())
        }
        FileFormat::Jsonl => {
            let mut rows = Vec::new();
            for line in reader.lines().map_while(Result::ok) {
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(t) {
                    rows.push(obj.into_iter().collect());
                    if rows.len() >= limit {
                        break;
                    }
                }
            }
            Ok(rows)
        }
        FileFormat::Csv => {
            let mut lines = reader.lines().map_while(Result::ok);
            let header_line = lines.next().ok_or_else(|| "CSV file is empty".to_string())?;
            let headers: Vec<String> = header_line.split(',').map(|h| h.trim().trim_matches('"').to_string()).collect();
            let mut rows = Vec::new();
            for line in lines {
                if line.trim().is_empty() {
                    continue;
                }
                let cols: Vec<&str> = line.split(',').collect();
                let mut row = Row::new();
                for (i, h) in headers.iter().enumerate() {
                    if let Some(val) = cols.get(i) {
                        row.insert(h.clone(), parse_scalar(val));
                    }
                }
                rows.push(row);
                if rows.len() >= limit {
                    break;
                }
            }
            Ok(rows)
        }
        FileFormat::Syslog => {
            let mut rows = Vec::new();
            for line in reader.lines().map_while(Result::ok) {
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let parts: Vec<&str> = t.splitn(5, ' ').collect();
                let mut row = Row::new();
                if parts.len() >= 5 {
                    row.insert("ts".into(), Value::String(format!("{} {} {}", parts[0], parts[1], parts[2])));
                    row.insert("host".into(), Value::String(parts[3].to_string()));
                    row.insert("message".into(), Value::String(parts[4].to_string()));
                    row.insert("severity".into(), Value::String(if t.to_lowercase().contains("err") || t.to_lowercase().contains("fail") { "ERROR".into() } else { "INFO".into() }));
                } else {
                    row.insert("message".into(), Value::String(t.to_string()));
                    row.insert("severity".into(), Value::String("INFO".into()));
                }
                rows.push(row);
                if rows.len() >= limit {
                    break;
                }
            }
            Ok(rows)
        }
    }
}

pub async fn run_stdio_rpc(command: &str, args: &[String], method: &str, params: Value) -> Result<Value, String> {
    let mut child = Command::new(command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {}", command, e))?;

    let mut stdin = child.stdin.take().ok_or_else(|| "No stdin".to_string())?;
    let stdout = child.stdout.take().ok_or_else(|| "No stdout".to_string())?;
    let payload = serde_json::json!({ "method": method, "params": params }).to_string();

    stdin.write_all(payload.as_bytes()).await.map_err(|e| e.to_string())?;
    stdin.write_all(b"\n").await.map_err(|e| e.to_string())?;
    stdin.flush().await.map_err(|e| e.to_string())?;
    drop(stdin);

    let mut reader = TokioBufReader::new(stdout).lines();
    let line = tokio::time::timeout(Duration::from_secs(8), reader.next_line())
        .await
        .map_err(|_| "Subprocess adapter timed out".to_string())?
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Subprocess adapter closed stdout without response".to_string())?;

    let _ = child.wait().await;
    serde_json::from_str::<Value>(&line).map_err(|e| format!("Invalid JSON from subprocess: {}", e))
}

fn is_safe_ident(ident: &str) -> bool {
    !ident.is_empty()
        && ident.len() <= 64
        && ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

async fn execute_sql_select(
    engine: &SqlEngine,
    dsn: &str,
    table: &str,
    auth: &ApiAuthConfig,
    tls_insecure: bool,
    limit: usize,
) -> Result<Vec<Row>, String> {
    if !is_safe_ident(table) {
        return Err(format!("Unsafe table identifier '{}'", table));
    }
    let query = format!("SELECT * FROM {} LIMIT {}", table, limit);

    match engine {
        SqlEngine::ClickhouseHttp => {
            let client = build_http_client(tls_insecure)?;
            let cfg = HttpApiConfig {
                url: format!("{}/?query={} FORMAT JSON", dsn.trim_end_matches('/'), query),
                method: "GET".into(),
                headers: HashMap::new(),
                auth: auth.clone(),
                tls_insecure_skip_verify: tls_insecure,
                response_path: Some("data".into()),
                entity_param: None,
            };
            let mut dummy = None;
            let req = resolve_auth_and_apply(&client, &cfg, &mut dummy, cfg.url.clone(), false, None).await?;
            let resp = req.send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("ClickHouse HTTP {}", resp.status()));
            }
            let json: Value = resp.json().await.map_err(|e| e.to_string())?;
            Ok(extract_rows_by_path(json, Some("data")))
        }
        SqlEngine::Sqlite => {
            let out = Command::new("sqlite3")
                .args(["-json", dsn, &query])
                .output()
                .await
                .map_err(|e| format!("sqlite3 CLI error: {}", e))?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).to_string());
            }
            let val: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
            Ok(extract_rows_by_path(val, None))
        }
        SqlEngine::Postgres => {
            let wrapped = format!("SELECT COALESCE(json_agg(t), '[]'::json) FROM ({}) t", query);
            let out = Command::new("psql")
                .args([dsn, "-t", "-A", "-c", &wrapped])
                .output()
                .await
                .map_err(|e| format!("psql CLI error: {}", e))?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).to_string());
            }
            let val: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
            Ok(extract_rows_by_path(val, None))
        }
        SqlEngine::Mysql => {
            let out = Command::new("mysql")
                .args([dsn, "--batch", "-e", &query])
                .output()
                .await
                .map_err(|e| format!("mysql CLI error: {}", e))?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).to_string());
            }
            let txt = String::from_utf8_lossy(&out.stdout);
            let mut lines = txt.lines();
            let Some(hdr) = lines.next() else { return Ok(vec![]) };
            let cols: Vec<&str> = hdr.split('\t').collect();
            Ok(lines
                .map(|ln| {
                    let vals: Vec<&str> = ln.split('\t').collect();
                    cols.iter()
                        .enumerate()
                        .filter_map(|(i, c)| vals.get(i).map(|v| ((*c).to_string(), parse_scalar(v))))
                        .collect()
                })
                .collect())
        }
    }
}

pub async fn probe_http_endpoint(cfg: &HttpApiConfig) -> Result<(Vec<String>, usize, u128), String> {
    let t0 = Instant::now();
    let client = build_http_client(cfg.tls_insecure_skip_verify)?;
    let mut dummy_cache = None;
    let req = resolve_auth_and_apply(
        &client,
        cfg,
        &mut dummy_cache,
        cfg.url.clone(),
        cfg.method.eq_ignore_ascii_case("POST"),
        None,
    )
    .await?;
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

        let rows = match &mut self.backend {
            AdapterBackend::HttpApi { cfg, cached_oauth_token } => {
                let client = build_http_client(cfg.tls_insecure_skip_verify)?;
                let mut full_url = cfg.url.clone();
                if let Some(ref ent) = req.entity_filter {
                    let param = cfg.entity_param.as_deref().unwrap_or("entity");
                    let sep = if full_url.contains('?') { '&' } else { '?' };
                    full_url.push_str(&format!("{}{}={}", sep, param, ent));
                }
                let is_post = cfg.method.eq_ignore_ascii_case("POST");
                let body = if is_post {
                    Some(serde_json::json!({ "entity": req.entity_filter, "limit": req.limit }))
                } else {
                    None
                };
                let http_req = resolve_auth_and_apply(
                    &client,
                    cfg,
                    cached_oauth_token,
                    full_url,
                    is_post,
                    body,
                )
                .await?;
                let resp = http_req.send().await.map_err(|e| e.to_string())?;
                if !resp.status().is_success() {
                    return Err(format!("Endpoint returned HTTP {}", resp.status()));
                }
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
            AdapterBackend::FileStream { path, format } => {
                read_file_stream_rows(path, *format, req.limit.saturating_mul(4).max(200))?
                    .into_iter()
                    .filter(|r| matches_entity(r, req.entity_filter.as_deref()))
                    .take(req.limit)
                    .collect()
            }
            AdapterBackend::StdioSubprocess { command, args } => {
                let resp = run_stdio_rpc(
                    command,
                    args,
                    "query_slice",
                    serde_json::json!({ "entity_filter": req.entity_filter, "limit": req.limit }),
                )
                .await?;
                extract_rows_by_path(resp, Some("rows"))
                    .into_iter()
                    .filter(|r| matches_entity(r, req.entity_filter.as_deref()))
                    .take(req.limit)
                    .collect()
            }
            AdapterBackend::Sql { engine, dsn, table, auth, tls_insecure } => {
                execute_sql_select(engine, dsn, table, auth, *tls_insecure, req.limit)
                    .await?
                    .into_iter()
                    .filter(|r| matches_entity(r, req.entity_filter.as_deref()))
                    .take(req.limit)
                    .collect()
            }
            AdapterBackend::Dormant { kind, dsn_hint } => {
                return Err(format!(
                    "Connector '{}' ({}) is dormant. Configure DSN ({}) or bind a File/SQL/API/Subprocess adapter.",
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
                .map(|name| FieldDef { name, data_type: "string".into(), clearance: Clearance::Internal })
                .collect(),
            supports_pushdown: vec!["filter".into()],
        },
        backend: AdapterBackend::HttpApi { cfg, cached_oauth_token: None },
        active: false,
    }
}

pub fn make_file_adapter(
    adapter_id: &str,
    path: String,
    format: FileFormat,
    layer: u8,
    fields: Vec<String>,
) -> RegisteredAdapter {
    RegisteredAdapter {
        manifest: IndexManifest {
            adapter_id: adapter_id.into(),
            kind: "file_stream".into(),
            dialect: format!("{:?}", format).to_lowercase(),
            layer,
            parent_adapter: None,
            trust_level: TrustLevel::Internal,
            concepts: fields.clone(),
            fields: fields
                .into_iter()
                .map(|name| FieldDef { name, data_type: "string".into(), clearance: Clearance::Internal })
                .collect(),
            supports_pushdown: vec![],
        },
        backend: AdapterBackend::FileStream { path, format },
        active: false,
    }
}

pub fn make_stdio_adapter(
    adapter_id: &str,
    command: String,
    args: Vec<String>,
    layer: u8,
    fields: Vec<String>,
) -> RegisteredAdapter {
    RegisteredAdapter {
        manifest: IndexManifest {
            adapter_id: adapter_id.into(),
            kind: "stdio_subprocess".into(),
            dialect: "json_rpc".into(),
            layer,
            parent_adapter: None,
            trust_level: TrustLevel::Internal,
            concepts: fields.clone(),
            fields: fields
                .into_iter()
                .map(|name| FieldDef { name, data_type: "string".into(), clearance: Clearance::Internal })
                .collect(),
            supports_pushdown: vec!["filter".into()],
        },
        backend: AdapterBackend::StdioSubprocess { command, args },
        active: false,
    }
}

pub fn make_sql_adapter(
    adapter_id: &str,
    engine: SqlEngine,
    dsn: String,
    table: String,
    auth: ApiAuthConfig,
    tls_insecure: bool,
    layer: u8,
    fields: Vec<String>,
) -> RegisteredAdapter {
    let dialect = match engine {
        SqlEngine::ClickhouseHttp => "clickhouse",
        SqlEngine::Sqlite => "sqlite",
        SqlEngine::Postgres => "postgres",
        SqlEngine::Mysql => "mysql",
    };
    RegisteredAdapter {
        manifest: IndexManifest {
            adapter_id: adapter_id.into(),
            kind: "sql".into(),
            dialect: dialect.into(),
            layer,
            parent_adapter: None,
            trust_level: TrustLevel::Verified,
            concepts: fields.clone(),
            fields: fields
                .into_iter()
                .map(|name| FieldDef { name, data_type: "string".into(), clearance: Clearance::Internal })
                .collect(),
            supports_pushdown: vec!["filter".into(), "aggregate".into()],
        },
        backend: AdapterBackend::Sql { engine, dsn, table, auth, tls_insecure },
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
                backend: AdapterBackend::Dormant { kind: kind.into(), dsn_hint: dsn.into() },
                active: false,
            },
        );
    }
    map
}
