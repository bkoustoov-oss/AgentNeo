use crate::types::{Clearance, IndexManifest, TrustLevel};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextNode {
    pub manifest: IndexManifest,
    pub children: Vec<String>,
}

/// Hierarchical Context Tree ("Police Nodes"): stores only index pointers,
/// layer hierarchy, trust, and clearance — never raw data.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContextTree {
    pub nodes: HashMap<String, ContextNode>,
}

impl ContextTree {
    pub fn new() -> Self {
        Self { nodes: HashMap::new() }
    }

    pub fn register(&mut self, manifest: IndexManifest) {
        let id = manifest.adapter_id.clone();
        let parent = manifest.parent_adapter.clone();
        self.nodes
            .entry(id.clone())
            .and_modify(|n| n.manifest = manifest.clone())
            .or_insert_with(|| ContextNode {
                manifest,
                children: Vec::new(),
            });

        if let Some(pid) = parent {
            if let Some(pnode) = self.nodes.get_mut(&pid) {
                if !pnode.children.contains(&id) {
                    pnode.children.push(id);
                }
            }
        }
    }

    /// Deterministic query-and-response routing: returns (routed_ids, dormant_ids, blocked_ids).
    pub fn route(
        &self,
        required_adapters: &[String],
        target_layer: Option<u8>,
        user_clearance: Clearance,
        require_trusted: bool,
    ) -> (Vec<String>, Vec<String>, Vec<String>) {
        let mut routed = Vec::new();
        let mut dormant = Vec::new();
        let mut blocked = Vec::new();

        let mut all_ids: Vec<String> = self.nodes.keys().cloned().collect();
        all_ids.sort();

        for id in all_ids {
            let node = &self.nodes[&id];
            let m = &node.manifest;

            let in_scope = required_adapters.is_empty() || required_adapters.contains(&id);
            let layer_match = target_layer.map_or(true, |l| m.layer == l);

            if !in_scope || !layer_match {
                dormant.push(id);
                continue;
            }

            if require_trusted && m.trust_level == TrustLevel::Untrusted {
                blocked.push(format!("{} (untrusted police node)", id));
                continue;
            }

            let has_accessible_field = m.fields.iter().any(|f| f.clearance <= user_clearance);
            if !m.fields.is_empty() && !has_accessible_field {
                blocked.push(format!("{} (insufficient clearance)", id));
                continue;
            }

            routed.push(id);
        }

        (routed, dormant, blocked)
    }

    pub fn accessible_fields(&self, adapter_id: &str, user_clearance: Clearance) -> Vec<String> {
        self.nodes
            .get(adapter_id)
            .map(|n| {
                n.manifest
                    .fields
                    .iter()
                    .filter(|f| f.clearance <= user_clearance)
                    .map(|f| f.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
}
