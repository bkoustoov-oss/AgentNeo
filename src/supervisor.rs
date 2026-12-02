use crate::adapters::{
    dormant_enterprise_adapters, make_file_adapter, make_http_adapter, make_sql_adapter,
    make_stdio_adapter, run_stdio_rpc, FileFormat, HttpApiConfig, QuerySliceReq, RegisteredAdapter,
    SqlEngine,
};
use crate::archetypes::evaluate_archetype;
use crate::context_tree::ContextTree;
use crate::ir::{compile_plan, IrOp};
use crate::logic_engine::deduce_logical_analysis;
use crate::nlu::{parse_question, NluOutcome};
use crate::presets::{builtin_adapters, builtin_gazetteer, builtin_profiles};
use crate::subagents::{SubAgentManager, SubAgentReport, SubAgentSpec};
use crate::types::{
    AgentResponse, ArchetypeBinding, ArchetypeKind, Clearance, CompanyBindingProfile, Deviation,
    GazetteerCandidate, ProofChain, ReasoningMode, RenderMode, Row, TraceStep,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};

static TRACE_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub trace_id: String,
    pub timestamp: String,
    pub actor_id: String,
    pub session_id: String,
    pub profile_id: String,
    pub question: String,
    pub status: String,
    pub routed_nodes: Vec<String>,
    pub deviations_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissEntry {
    pub trace_id: String,
    pub timestamp: String,
    pub profile_id: String,
    pub question: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct SessionState {
    pub preferences: HashMap<String, String>,
    pub pending_question: Option<(String, ReasoningMode)>,
}

pub struct Supervisor {
    pub tree: ContextTree,
    pub adapters: HashMap<String, RegisteredAdapter>,
    pub profiles: HashMap<String, CompanyBindingProfile>,
    pub gazetteer: Vec<GazetteerCandidate>,
    pub observed_entities: HashSet<String>,
    pub subagents: SubAgentManager,
    pub active_profile_id: String,
    pub sessions: HashMap<String, SessionState>,
    pub audit_log: Vec<AuditEntry>,
    pub miss_queue: Vec<MissEntry>,
    pub worm_path: Option<String>,
}

impl Supervisor {
    pub fn new(worm_path: Option<String>) -> Self {
        let mut tree = ContextTree::new();
        let mut adapters = builtin_adapters();
        for (k, v) in dormant_enterprise_adapters() {
            adapters.entry(k).or_insert(v);
        }
        for adapter in adapters.values() {
            tree.register(adapter.manifest.clone());
        }

        let mut profiles = HashMap::new();
        for p in builtin_profiles() {
            profiles.insert(p.profile_id.clone(), p);
        }

        Self {
            tree,
            adapters,
            profiles,
            gazetteer: builtin_gazetteer(),
            observed_entities: HashSet::new(),
            subagents: SubAgentManager::new(),
            active_profile_id: "network_osi".into(),
            sessions: HashMap::new(),
            audit_log: Vec::new(),
            miss_queue: Vec::new(),
            worm_path,
        }
    }

    pub fn set_active_profile(&mut self, profile_id: &str) -> Result<(), String> {
        if !self.profiles.contains_key(profile_id) {
            return Err(format!("Unknown profile '{}'", profile_id));
        }
        self.active_profile_id = profile_id.to_string();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn register_adapter_and_profile(
        &mut self,
        profile_id: &str,
        company_name: &str,
        domain: &str,
        adapter: RegisteredAdapter,
        layer: u8,
        archetype: ArchetypeKind,
        entity_field: &str,
        metric_or_state_field: &str,
        tolerances: HashMap<String, f64>,
        allowed_states: Vec<String>,
    ) {
        let adapter_id = adapter.manifest.adapter_id.clone();
        self.tree.register(adapter.manifest.clone());
        self.adapters.insert(adapter_id.clone(), adapter);

        let mut role_map = HashMap::new();
        role_map.insert("entity".into(), entity_field.into());
        match archetype {
            ArchetypeKind::BaselineEnvelope => { role_map.insert("metric".into(), metric_or_state_field.into()); }
            ArchetypeKind::StateLifecycle => { role_map.insert("state".into(), metric_or_state_field.into()); }
            ArchetypeKind::FlowConservation => { role_map.insert("flow_in".into(), metric_or_state_field.into()); }
            ArchetypeKind::SpaceTimeContinuity => { role_map.insert("distance_km".into(), metric_or_state_field.into()); }
        }

        let profile = CompanyBindingProfile {
            profile_id: profile_id.into(),
            company_name: company_name.into(),
            domain: domain.into(),
            lexicon_aliases: HashMap::new(),
            archetypes: vec![ArchetypeBinding {
                archetype,
                layer,
                adapter_id,
                role_map,
                tolerances,
                allowed_states,
            }],
            drill_down_links: vec![],
            default_render: RenderMode::Table,
        };
        self.profiles.insert(profile_id.into(), profile);
        self.active_profile_id = profile_id.into();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_custom_api_binding(
        &mut self,
        profile_id: &str,
        company_name: &str,
        adapter_id: &str,
        cfg: HttpApiConfig,
        layer: u8,
        archetype: ArchetypeKind,
        entity_field: &str,
        metric_or_state_field: &str,
        tolerances: HashMap<String, f64>,
        allowed_states: Vec<String>,
    ) {
        let adapter = make_http_adapter(
            adapter_id,
            cfg,
            layer,
            vec!["api".into(), "custom".into(), entity_field.into(), metric_or_state_field.into()],
            vec![entity_field.into(), metric_or_state_field.into()],
        );
        self.register_adapter_and_profile(
            profile_id, company_name, "Custom Internal Debug API", adapter,
            layer, archetype, entity_field, metric_or_state_field, tolerances, allowed_states,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_file_binding(
        &mut self,
        profile_id: &str,
        company_name: &str,
        adapter_id: &str,
        path: String,
        format: FileFormat,
        layer: u8,
        archetype: ArchetypeKind,
        entity_field: &str,
        metric_or_state_field: &str,
        tolerances: HashMap<String, f64>,
        allowed_states: Vec<String>,
    ) {
        let adapter = make_file_adapter(
            adapter_id, path, format, layer,
            vec![entity_field.into(), metric_or_state_field.into()],
        );
        self.register_adapter_and_profile(
            profile_id, company_name, "Local File / Log Stream", adapter,
            layer, archetype, entity_field, metric_or_state_field, tolerances, allowed_states,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_stdio_binding(
        &mut self,
        profile_id: &str,
        company_name: &str,
        adapter_id: &str,
        command: String,
        args: Vec<String>,
        layer: u8,
        archetype: ArchetypeKind,
        entity_field: &str,
        metric_or_state_field: &str,
        tolerances: HashMap<String, f64>,
        allowed_states: Vec<String>,
    ) {
        let adapter = make_stdio_adapter(
            adapter_id, command, args, layer,
            vec![entity_field.into(), metric_or_state_field.into()],
        );
        self.register_adapter_and_profile(
            profile_id, company_name, "External Subprocess SDK Adapter", adapter,
            layer, archetype, entity_field, metric_or_state_field, tolerances, allowed_states,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_sql_binding(
        &mut self,
        profile_id: &str,
        company_name: &str,
        adapter_id: &str,
        engine: SqlEngine,
        dsn: String,
        table: String,
        auth: crate::adapters::ApiAuthConfig,
        tls_insecure: bool,
        layer: u8,
        archetype: ArchetypeKind,
        entity_field: &str,
        metric_or_state_field: &str,
        tolerances: HashMap<String, f64>,
        allowed_states: Vec<String>,
    ) {
        let adapter = make_sql_adapter(
            adapter_id, engine, dsn, table, auth, tls_insecure, layer,
            vec![entity_field.into(), metric_or_state_field.into()],
        );
        self.register_adapter_and_profile(
            profile_id, company_name, "Read-Only SQL Connector", adapter,
            layer, archetype, entity_field, metric_or_state_field, tolerances, allowed_states,
        );
    }

    fn entity_role_keys(&self) -> HashSet<String> {
        let mut keys: HashSet<String> = ["src_ip", "order_id", "courier_id", "msisdn", "acct_id", "entity"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        for p in self.profiles.values() {
            for ab in &p.archetypes {
                if let Some(col) = ab.role_map.get("entity") {
                    keys.insert(col.clone());
                }
            }
        }
        keys
    }

    fn record_observed_entities(&mut self, rows: &[Row]) {
        let keys = self.entity_role_keys();
        for r in rows {
            for k in &keys {
                if let Some(serde_json::Value::String(s)) = r.get(k) {
                    self.observed_entities.insert(s.clone());
                }
            }
        }
    }

    fn known_entities(&self) -> Vec<String> {
        let mut ents = self.observed_entities.clone();
        let keys = self.entity_role_keys();
        for g in &self.gazetteer {
            ents.insert(g.value.clone());
        }
        for adapter in self.adapters.values() {
            if let crate::adapters::AdapterBackend::JsonFeed { rows } = &adapter.backend {
                for r in rows {
                    for k in &keys {
                        if let Some(serde_json::Value::String(s)) = r.get(k) {
                            ents.insert(s.clone());
                        }
                    }
                }
            }
        }
        ents.into_iter().collect()
    }

    pub async fn ask(
        &mut self,
        session_id: &str,
        question: &str,
        default_mode: ReasoningMode,
        clearance: Clearance,
    ) -> AgentResponse {
        self.ask_as("local", session_id, question, default_mode, clearance).await
    }

    pub async fn ask_as(
        &mut self,
        actor_id: &str,
        session_id: &str,
        question: &str,
        default_mode: ReasoningMode,
        clearance: Clearance,
    ) -> AgentResponse {
        let seq = TRACE_SEQ.fetch_add(1, Ordering::SeqCst);
        let trace_id = format!("tr-{:05}", seq);
        let mut trace = Vec::new();

        // Reset active markers so sidebar reflects only the current routed query
        for a in self.adapters.values_mut() {
            a.active = false;
        }

        let profile = self.profiles[&self.active_profile_id].clone();
        let prefs = self
            .sessions
            .entry(session_id.to_string())
            .or_default()
            .preferences
            .clone();
        let known = self.known_entities();

        let needs = match parse_question(
            question,
            default_mode,
            profile.default_render,
            &profile.lexicon_aliases,
            &known,
            &self.gazetteer,
            &prefs,
        ) {
            NluOutcome::Ok(n) => n,
            NluOutcome::Clarify { prompt, options, tokens } => {
                trace.push(TraceStep { stage: "nlu_clarify".into(), detail: json!({ "tokens": tokens, "prompt": prompt }) });
                self.sessions.entry(session_id.to_string()).or_default().pending_question = Some((question.into(), default_mode));
                self.record_miss(&trace_id, &profile.profile_id, question, "clarify", &prompt);
                self.record_audit(&trace_id, actor_id, session_id, &profile.profile_id, question, "clarify", &[], 0);
                return AgentResponse::Clarify { trace_id, prompt, options, trace };
            }
            NluOutcome::Reject { reason, nearest, tokens } => {
                trace.push(TraceStep { stage: "nlu_reject".into(), detail: json!({ "tokens": tokens, "reason": reason }) });
                self.record_miss(&trace_id, &profile.profile_id, question, "reject", &reason);
                self.record_audit(&trace_id, actor_id, session_id, &profile.profile_id, question, "reject", &[], 0);
                return AgentResponse::Reject { trace_id, reason, nearest_capabilities: nearest, trace };
            }
        };

        trace.push(TraceStep {
            stage: "nlu_resolved".into(),
            detail: serde_json::to_value(&needs).unwrap_or_default(),
        });

        let profile_adapters: Vec<String> = profile.archetypes.iter().map(|a| a.adapter_id.clone()).collect();
        let (routed, dormant, blocked) = self.tree.route(&profile_adapters, needs.target_layer, clearance, true);
        trace.push(TraceStep {
            stage: "context_tree_route".into(),
            detail: json!({ "routed": routed, "dormant_count": dormant.len(), "blocked": blocked }),
        });

        let dialects: Vec<(String, String)> = routed
            .iter()
            .map(|id| {
                let d = self.adapters.get(id).map(|a| a.manifest.dialect.clone()).unwrap_or_else(|| "postgres".into());
                (id.clone(), d)
            })
            .collect();
        let accessible: Vec<(String, Vec<String>)> = routed
            .iter()
            .map(|id| (id.clone(), self.tree.accessible_fields(id, clearance)))
            .collect();

        let plan = compile_plan(&needs, &profile, &routed, &dialects, &accessible);
        trace.push(TraceStep {
            stage: "ir_plan".into(),
            detail: serde_json::to_value(&plan).unwrap_or_default(),
        });

        let mut collected_rows: HashMap<String, Vec<Row>> = HashMap::new();
        let mut all_rows: Vec<Row> = Vec::new();
        let mut deviations: Vec<Deviation> = Vec::new();
        let mut proofs: Vec<ProofChain> = Vec::new();
        let mut visited_adapters: Vec<String> = Vec::new();

        for op in &plan.ops {
            match op {
                IrOp::Fetch { adapter_id, entity_filter, limit, .. } => {
                    let fetch_res = if let Some(adapter) = self.adapters.get_mut(adapter_id) {
                        Some(adapter.query_slice(&QuerySliceReq { entity_filter: entity_filter.clone(), limit: *limit }).await)
                    } else {
                        None
                    };
                    if let Some(res) = fetch_res {
                        match res {
                            Ok(resp) => {
                                visited_adapters.push(adapter_id.clone());
                                self.record_observed_entities(&resp.rows);
                                trace.push(TraceStep {
                                    stage: "adapter_fetch".into(),
                                    detail: json!({ "adapter": adapter_id, "rows": resp.rows.len(), "exec_ms": resp.exec_ms }),
                                });
                                collected_rows.insert(adapter_id.clone(), resp.rows);
                            }
                            Err(e) => {
                                trace.push(TraceStep {
                                    stage: "adapter_error".into(),
                                    detail: json!({ "adapter": adapter_id, "error": e }),
                                });
                            }
                        }
                    }
                }
                IrOp::FilterFields { adapter_id, allowed_fields } => {
                    if let Some(rows) = collected_rows.get_mut(adapter_id) {
                        for r in rows.iter_mut() {
                            r.retain(|k, _| allowed_fields.contains(k));
                        }
                        all_rows.extend(rows.clone());
                    }
                }
                IrOp::BindArchetype { binding } => {
                    if let Some(rows) = collected_rows.get(&binding.adapter_id) {
                        let (d, p) = evaluate_archetype(binding, rows);
                        deviations.extend(d);
                        proofs.extend(p);
                    }
                }
                IrOp::DrillDownLayer { from_layer, to_layer, to_adapter, join_key, .. } => {
                    let flagged_entities: Vec<String> = deviations
                        .iter()
                        .filter(|d| d.layer == *from_layer)
                        .map(|d| d.entity.clone())
                        .collect();
                    if !flagged_entities.is_empty() && !visited_adapters.contains(to_adapter) {
                        let mut drilled_any = false;
                        for ent in &flagged_entities {
                            let drill_res = if let Some(adapter) = self.adapters.get_mut(to_adapter) {
                                adapter.query_slice(&QuerySliceReq { entity_filter: Some(ent.clone()), limit: 25 }).await.ok()
                            } else {
                                None
                            };
                            if let Some(resp) = drill_res {
                                drilled_any = true;
                                self.record_observed_entities(&resp.rows);
                                trace.push(TraceStep {
                                    stage: "bounded_drill_down".into(),
                                    detail: json!({
                                        "from_layer": from_layer,
                                        "to_layer": to_layer,
                                        "to_adapter": to_adapter,
                                        "join_key": join_key,
                                        "entity": ent,
                                        "rows": resp.rows.len()
                                    }),
                                });
                                if let Some(ab) = profile.archetypes.iter().find(|a| &a.adapter_id == to_adapter) {
                                    let (d, p) = evaluate_archetype(ab, &resp.rows);
                                    deviations.extend(d);
                                    proofs.extend(p);
                                }
                                all_rows.extend(resp.rows);
                            }
                        }
                        if drilled_any {
                            visited_adapters.push(to_adapter.clone());
                        }
                    }
                }
                IrOp::JoinPlan { .. } | IrOp::EmitOutput { .. } => {}
            }
        }

        let logic = if needs.mode == ReasoningMode::Anomaly {
            deduce_logical_analysis(&deviations, &proofs, &profile)
        } else {
            crate::logic_engine::LogicAnalysisResult {
                root_causes: vec![],
                suppressed_symptoms_count: 0,
                rules_fired: vec![],
            }
        };
        if !logic.root_causes.is_empty() {
            trace.push(TraceStep {
                stage: "logic_deduction".into(),
                detail: json!({
                    "rules_fired": logic.rules_fired,
                    "root_causes": logic.root_causes.len(),
                    "suppressed_symptoms": logic.suppressed_symptoms_count,
                }),
            });
        }

        let render_payload = build_render_payload(needs.render_mode, &all_rows);
        let summary = match needs.mode {
            ReasoningMode::Audit => format!(
                "Audit complete for '{}' ({}): {} rows observed across {:?} (0 bytes stored locally).",
                profile.company_name, needs.intent, all_rows.len(), visited_adapters
            ),
            ReasoningMode::Anomaly => format!(
                "Logical analysis for '{}': {} root cause(s) deduced ({} downstream symptom(s) linked, {} deviation(s)) across {:?}.",
                profile.company_name, logic.root_causes.len(), logic.suppressed_symptoms_count, deviations.len(), visited_adapters
            ),
        };

        self.record_audit(&trace_id, actor_id, session_id, &profile.profile_id, question, "ok", &visited_adapters, deviations.len());

        AgentResponse::Ok {
            trace_id,
            profile_id: profile.profile_id,
            mode: needs.mode,
            render_mode: needs.render_mode,
            summary,
            rows: all_rows,
            deviations,
            proofs,
            root_causes: logic.root_causes,
            suppressed_symptoms_count: logic.suppressed_symptoms_count,
            sql_emitted: plan.sql_emitted,
            render_payload,
            routed_nodes: visited_adapters,
            dormant_nodes: dormant,
            trace,
        }
    }

    pub async fn run_subagent(&mut self, subagent_id: &str, actor_id: &str) -> Result<SubAgentReport, String> {
        let spec: SubAgentSpec = self
            .subagents
            .specs
            .get(subagent_id)
            .cloned()
            .ok_or_else(|| format!("Sub-agent '{}' not found", subagent_id))?;

        let t0 = std::time::Instant::now();
        if let Some(ref cmd) = spec.subprocess_cmd.as_ref().filter(|s| !s.trim().is_empty()) {
            let mut parts = cmd.split_whitespace();
            let bin = parts.next().ok_or_else(|| "Empty subprocess command".to_string())?;
            let args: Vec<String> = parts.map(String::from).collect();
            let res = run_stdio_rpc(
                bin,
                &args,
                "query_slice",
                json!({ "role": spec.role, "question": spec.question, "limit": 50 }),
            )
            .await?;
            let rows_len = res.get("rows").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
            let report = SubAgentReport {
                subagent_id: spec.id.clone(),
                name: spec.name.clone(),
                role: spec.role.clone(),
                trace_id: format!("sa-ext-{}", spec.id),
                status: "ok".into(),
                summary: format!("External subprocess sub-agent '{}' returned {} rows.", spec.name, rows_len),
                root_causes_count: 0,
                deviations_count: 0,
                exec_ms: t0.elapsed().as_millis(),
                ran_at: Utc::now().to_rfc3339(),
            };
            self.subagents.record_report(report.clone());
            return Ok(report);
        }

        let prev_profile = self.active_profile_id.clone();
        if self.profiles.contains_key(&spec.profile_id) {
            self.active_profile_id = spec.profile_id.clone();
        }
        let resp = self
            .ask_as(
                &format!("subagent:{}({})", spec.id, actor_id),
                &format!("sa-{}", spec.id),
                &spec.question,
                spec.mode,
                spec.clearance,
            )
            .await;
        self.active_profile_id = prev_profile;

        let report = match resp {
            AgentResponse::Ok {
                trace_id,
                summary,
                root_causes,
                deviations,
                ..
            } => SubAgentReport {
                subagent_id: spec.id,
                name: spec.name,
                role: spec.role,
                trace_id,
                status: "ok".into(),
                summary,
                root_causes_count: root_causes.len(),
                deviations_count: deviations.len(),
                exec_ms: t0.elapsed().as_millis(),
                ran_at: Utc::now().to_rfc3339(),
            },
            AgentResponse::Clarify { trace_id, prompt, .. } => SubAgentReport {
                subagent_id: spec.id,
                name: spec.name,
                role: spec.role,
                trace_id,
                status: "clarify".into(),
                summary: prompt,
                root_causes_count: 0,
                deviations_count: 0,
                exec_ms: t0.elapsed().as_millis(),
                ran_at: Utc::now().to_rfc3339(),
            },
            AgentResponse::Reject { trace_id, reason, .. } => SubAgentReport {
                subagent_id: spec.id,
                name: spec.name,
                role: spec.role,
                trace_id,
                status: "reject".into(),
                summary: reason,
                root_causes_count: 0,
                deviations_count: 0,
                exec_ms: t0.elapsed().as_millis(),
                ran_at: Utc::now().to_rfc3339(),
            },
        };
        self.subagents.record_report(report.clone());
        Ok(report)
    }

    pub async fn clarify(
        &mut self,
        session_id: &str,
        slot: &str,
        value: &str,
        clearance: Clearance,
    ) -> AgentResponse {
        self.clarify_as("local", session_id, slot, value, clearance).await
    }

    pub async fn clarify_as(
        &mut self,
        actor_id: &str,
        session_id: &str,
        slot: &str,
        value: &str,
        clearance: Clearance,
    ) -> AgentResponse {
        let sess = self.sessions.entry(session_id.to_string()).or_default();
        sess.preferences.insert(slot.to_string(), value.to_string());
        let pending = sess.pending_question.take();

        if let Some((q, mode)) = pending {
            self.ask_as(actor_id, session_id, &q, mode, clearance).await
        } else {
            AgentResponse::Reject {
                trace_id: "tr-clarify-none".into(),
                reason: "No pending question in session.".into(),
                nearest_capabilities: vec![],
                trace: vec![],
            }
        }
    }

    fn record_miss(&mut self, trace_id: &str, profile_id: &str, question: &str, kind: &str, detail: &str) {
        self.miss_queue.push(MissEntry {
            trace_id: trace_id.into(),
            timestamp: Utc::now().to_rfc3339(),
            profile_id: profile_id.into(),
            question: question.into(),
            kind: kind.into(),
            detail: detail.into(),
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn record_audit(
        &mut self,
        trace_id: &str,
        actor_id: &str,
        session_id: &str,
        profile_id: &str,
        question: &str,
        status: &str,
        routed: &[String],
        deviations_count: usize,
    ) {
        let entry = AuditEntry {
            trace_id: trace_id.into(),
            timestamp: Utc::now().to_rfc3339(),
            actor_id: actor_id.into(),
            session_id: session_id.into(),
            profile_id: profile_id.into(),
            question: question.into(),
            status: status.into(),
            routed_nodes: routed.to_vec(),
            deviations_count,
        };
        if let Some(ref path) = self.worm_path {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                if let Ok(line) = serde_json::to_string(&entry) {
                    let _ = writeln!(f, "{}", line);
                }
            }
        }
        self.audit_log.push(entry);
    }
}

fn build_render_payload(mode: RenderMode, rows: &[Row]) -> serde_json::Value {
    match mode {
        RenderMode::Map => {
            let markers: Vec<_> = rows
                .iter()
                .filter(|r| r.contains_key("lat") && r.contains_key("lon"))
                .map(|r| json!({ "lat": r["lat"], "lon": r["lon"], "label": r.get("tower_id").or_else(|| r.get("courier_id")).unwrap_or(&json!("node")) }))
                .collect();
            json!({ "kind": "geojson_markers", "markers": markers })
        }
        RenderMode::Chart => json!({ "kind": "series", "points": rows.len() }),
        RenderMode::Summary => json!({ "kind": "summary", "row_count": rows.len() }),
        RenderMode::Table => json!({ "kind": "table", "row_count": rows.len() }),
    }
}
