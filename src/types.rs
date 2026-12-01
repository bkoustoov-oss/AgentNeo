use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningMode {
    Audit,
    Anomaly,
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
pub struct FieldDef {
    pub name: String,
    pub data_type: String,
    pub clearance: Clearance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexManifest {
    pub adapter_id: String,
    pub kind: String,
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
pub struct CompanyBindingProfile {
    pub profile_id: String,
    pub company_name: String,
    pub domain: String,
    pub lexicon_aliases: HashMap<String, Vec<String>>,
    pub archetypes: Vec<ArchetypeBinding>,
    pub drill_down_links: Vec<DrillDownLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillDownLink {
    pub from_layer: u8,
    pub to_layer: u8,
    pub to_adapter: String,
    pub join_key: String,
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
        summary: String,
        rows: Vec<Row>,
        deviations: Vec<Deviation>,
        proofs: Vec<ProofChain>,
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
