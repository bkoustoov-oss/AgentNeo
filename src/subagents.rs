use crate::types::{Clearance, ReasoningMode};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubAgentSpec {
    pub id: String,
    pub name: String,
    pub role: String,
    pub profile_id: String,
    pub question: String,
    pub mode: ReasoningMode,
    pub max_steps: u8,
    pub clearance: Clearance,
    pub auto_spawn_on_anomaly: bool,
    pub subprocess_cmd: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubAgentReport {
    pub subagent_id: String,
    pub name: String,
    pub role: String,
    pub trace_id: String,
    pub status: String,
    pub summary: String,
    pub root_causes_count: usize,
    pub deviations_count: usize,
    pub exec_ms: u128,
    pub ran_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct SubAgentManager {
    pub specs: BTreeMap<String, SubAgentSpec>,
    pub reports: Vec<SubAgentReport>,
    next_seq: u64,
}

impl SubAgentManager {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create(
        &mut self,
        name: String,
        role: String,
        profile_id: String,
        question: String,
        mode: ReasoningMode,
        max_steps: u8,
        clearance: Clearance,
        auto_spawn_on_anomaly: bool,
        subprocess_cmd: Option<String>,
    ) -> SubAgentSpec {
        self.next_seq += 1;
        let id = format!("sa-{:03}", self.next_seq);
        let spec = SubAgentSpec {
            id: id.clone(),
            name,
            role,
            profile_id,
            question,
            mode,
            max_steps: max_steps.max(1).min(8),
            clearance,
            auto_spawn_on_anomaly,
            subprocess_cmd,
            created_at: Utc::now().to_rfc3339(),
        };
        self.specs.insert(id, spec.clone());
        spec
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.specs.remove(id).is_some()
    }

    pub fn record_report(&mut self, report: SubAgentReport) {
        self.reports.push(report);
    }
}
