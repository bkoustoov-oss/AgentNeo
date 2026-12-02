use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningMode {
    Audit,
    Anomaly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderMode {
    Table,
    Summary,
    Chart,
    Map,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeWindow {
    pub from: String,
    pub to: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clearance {
    Public,
    Internal,
    Restricted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    Verified,
    Internal,
    Untrusted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchetypeKind {
    StateLifecycle,
    BaselineEnvelope,
    FlowConservation,
    SpaceTimeContinuity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "strategy", rename_all = "snake_case")]
pub enum JoinStrategy {
    Direct,
    FanOutMerge { merge_spec: String },
    Pushdown { small_side: String },
    StagedSemiJoin { key_cap: usize },
    Prematerialized { table: String, freshness: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GazetteerCandidate {
    pub value: String,
    pub column: String,
    pub kind: String,
    pub base_score: f64,
    pub compat: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldDef {
    pub name: String,
    pub data_type: String,
    pub clearance: Clearance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexManifest {
    pub adapter_id: String,
    pub kind: String,
    pub dialect: String,
    pub layer: u8,
    pub parent_adapter: Option<String>,
    pub trust_level: TrustLevel,
    pub concepts: Vec<String>,
    pub fields: Vec<FieldDef>,
    pub supports_pushdown: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchetypeBinding {
    pub archetype: ArchetypeKind,
    pub layer: u8,
    pub adapter_id: String,
    pub role_map: HashMap<String, String>,
    pub tolerances: HashMap<String, f64>,
    pub allowed_states: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillDownLink {
    pub from_layer: u8,
    pub to_layer: u8,
    pub to_adapter: String,
    pub join_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanyBindingProfile {
    pub profile_id: String,
    pub company_name: String,
    pub domain: String,
    pub lexicon_aliases: HashMap<String, Vec<String>>,
    pub archetypes: Vec<ArchetypeBinding>,
    pub drill_down_links: Vec<DrillDownLink>,
    pub default_render: RenderMode,
}

pub type Row = HashMap<String, serde_json::Value>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deviation {
    pub archetype: ArchetypeKind,
    pub layer: u8,
    pub adapter_id: String,
    pub entity: String,
    pub ideal: String,
    pub observed: String,
    pub tolerance: String,
    pub severity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofChain {
    pub premise_ideal: String,
    pub premise_observed: String,
    pub rule: String,
    pub conclusion: String,
    pub layer: u8,
    pub entity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CausalConclusion {
    pub id: String,
    pub entity: String,
    pub root_layer: u8,
    pub rule_id: String,
    pub conclusion: String,
    pub premises: Vec<String>,
    pub causal_path: String,
    pub derived_symptoms: Vec<String>,
    pub counterfactual: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceStep {
    pub stage: String,
    pub detail: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClarifyOption {
    pub id: String,
    pub label: String,
    pub slot: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AgentResponse {
    Ok {
        trace_id: String,
        profile_id: String,
        mode: ReasoningMode,
        render_mode: RenderMode,
        summary: String,
        rows: Vec<Row>,
        deviations: Vec<Deviation>,
        proofs: Vec<ProofChain>,
        root_causes: Vec<CausalConclusion>,
        suppressed_symptoms_count: usize,
        sql_emitted: Vec<String>,
        render_payload: serde_json::Value,
        routed_nodes: Vec<String>,
        dormant_nodes: Vec<String>,
        trace: Vec<TraceStep>,
    },
    Clarify {
        trace_id: String,
        prompt: String,
        options: Vec<ClarifyOption>,
        trace: Vec<TraceStep>,
    },
    Reject {
        trace_id: String,
        reason: String,
        nearest_capabilities: Vec<String>,
        trace: Vec<TraceStep>,
    },
}
