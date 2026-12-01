use crate::adapters::{dormant_enterprise_adapters, make_http_adapter, QuerySliceReq, RegisteredAdapter};
use crate::archetypes::evaluate_archetype;
use crate::context_tree::ContextTree;
use crate::ir::{compile_plan, IrOp};
use crate::nlu::{parse_question, NluOutcome};
use crate::presets::{builtin_adapters, builtin_profiles};
use crate::types::{
    AgentResponse, ArchetypeBinding, ArchetypeKind, Clearance, CompanyBindingProfile, Deviation,
    ProofChain, ReasoningMode, Row, TraceStep,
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
    pub session_id: String,
    pub profile_id: String,
    pub question: String,
    pub status: String,
    pub routed_nodes: Vec<String>,
    pub deviations_count: usize,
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
    pub active_profile_id: String,
    pub sessions: HashMap<String, SessionState>,
    pub audit_log: Vec<AuditEntry>,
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
            active_profile_id: "network_osi".into(),
            sessions: HashMap::new(),
            audit_log: Vec::new(),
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

    pub fn register_custom_api_binding(
        &mut self,
        profile_id: &str,
        company_name: &str,
        adapter_id: &str,
        url: &str,
        layer: u8,
        archetype: ArchetypeKind,
        entity_field: &str,
        metric_or_state_field: &str,
    ) {
        let adapter = make_http_adapter(
            adapter_id,
            url,
            layer,
            vec!["api".into(), "custom".into(), entity_field.into(), metric_or_state_field.into()],
            vec![entity_field.into(), metric_or_state_field.into()],
        );
        self.tree.register(adapter.manifest.clone());
        self.adapters.insert(adapter_id.to_string(), adapter);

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
            domain: "Custom Internal Debug API".into(),
            lexicon_aliases: HashMap::new(),
            archetypes: vec![ArchetypeBinding {
                archetype,
                layer,
                adapter_id: adapter_id.into(),
                role_map,
                tolerances: HashMap::new(),
                allowed_states: vec![],
            }],
            drill_down_links: vec![],
        };
        self.profiles.insert(profile_id.into(), profile);
        self.active_profile_id = profile_id.into();
    }

    fn known_entities(&self) -> Vec<String> {
        let mut ents = HashSet::new();
        for adapter in self.adapters.values() {
            if let crate::adapters::AdapterBackend::JsonFeed { rows } = &adapter.backend {
                for r in rows {
                    for k in ["src_ip", "order_id", "courier_id"] {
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
        let seq = TRACE_SEQ.fetch_add(1, Ordering::SeqCst);
        let trace_id = format!("tr-{:05}", seq);
        let mut trace = Vec::new();

        let profile = self.profiles[&self.active_profile_id].clone();
        let prefs = self
            .sessions
            .entry(session_id.to_string())
            .or_default()
            .preferences
            .clone();
        let known = self.known_entities();

        let needs = match parse_question(question, default_mode, &profile.lexicon_aliases, &known, &prefs) {
            NluOutcome::Ok(n) => n,
            NluOutcome::Clarify { prompt, options, tokens } => {
                trace.push(TraceStep { stage: "nlu_clarify".into(), detail: json!({ "tokens": tokens, "prompt": prompt }) });
                self.sessions.entry(session_id.to_string()).or_default().pending_question = Some((question.into(), default_mode));
                self.record_audit(&trace_id, session_id, &profile.profile_id, question, "clarify", &[], 0);
                return AgentResponse::Clarify { trace_id, prompt, options, trace };
            }
            NluOutcome::Reject { reason, nearest, tokens } => {
                trace.push(TraceStep { stage: "nlu_reject".into(), detail: json!({ "tokens": tokens, "reason": reason }) });
                self.record_audit(&trace_id, session_id, &profile.profile_id, question, "reject", &[], 0);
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

        let accessible: Vec<(String, Vec<String>)> = routed
            .iter()
            .map(|id| (id.clone(), self.tree.accessible_fields(id, clearance)))
            .collect();

        let plan = compile_plan(&needs, &profile, &routed, &accessible);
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
                    if let Some(adapter) = self.adapters.get_mut(adapter_id) {
                        match adapter.query_slice(&QuerySliceReq { entity_filter: entity_filter.clone(), limit: *limit }).await {
                            Ok(resp) => {
                                visited_adapters.push(adapter_id.clone());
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
                    // Bounded causal drill-down: only trigger if an anomaly was detected at from_layer
                    let flagged_entities: Vec<String> = deviations
                        .iter()
                        .filter(|d| d.layer == *from_layer)
                        .map(|d| d.entity.clone())
                        .collect();
                    if !flagged_entities.is_empty() && !visited_adapters.contains(to_adapter) {
                        for ent in &flagged_entities {
                            if let Some(adapter) = self.adapters.get_mut(to_adapter) {
                                if let Ok(resp) = adapter.query_slice(&QuerySliceReq { entity_filter: Some(ent.clone()), limit: 25 }).await {
                                    if !visited_adapters.contains(to_adapter) {
                                        visited_adapters.push(to_adapter.clone());
                                    }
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
                        }
                    }
                }
                IrOp::EmitOutput { .. } => {}
            }
        }

        let summary = match needs.mode {
            ReasoningMode::Audit => format!(
                "Audit complete for '{}' ({}): {} rows observed across {:?} (stored 0 bytes locally).",
                profile.company_name, needs.intent, all_rows.len(), visited_adapters
            ),
            ReasoningMode::Anomaly => format!(
                "Otto-Cycle analysis for '{}': {} anomaly deviation(s) & {} proof chain(s) across {:?}.",
                profile.company_name, deviations.len(), proofs.len(), visited_adapters
            ),
        };

        self.record_audit(&trace_id, session_id, &profile.profile_id, question, "ok", &visited_adapters, deviations.len());

        AgentResponse::Ok {
            trace_id,
            profile_id: profile.profile_id,
            mode: needs.mode,
            summary,
            rows: all_rows,
            deviations,
            proofs,
            routed_nodes: visited_adapters,
            dormant_nodes: dormant,
            trace,
        }
    }

    pub async fn clarify(
        &mut self,
        session_id: &str,
        slot: &str,
        value: &str,
        clearance: Clearance,
    ) -> AgentResponse {
        let sess = self.sessions.entry(session_id.to_string()).or_default();
        sess.preferences.insert(slot.to_string(), value.to_string());
        let pending = sess.pending_question.take();

        if let Some((q, mode)) = pending {
            self.ask(session_id, &q, mode, clearance).await
        } else {
            AgentResponse::Reject {
                trace_id: "tr-clarify-none".into(),
                reason: "No pending question in session.".into(),
                nearest_capabilities: vec![],
                trace: vec![],
            }
        }
    }

    fn record_audit(
        &mut self,
        trace_id: &str,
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
