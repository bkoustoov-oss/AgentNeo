use crate::types::{ArchetypeKind, CausalConclusion, CompanyBindingProfile, Deviation, ProofChain};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone)]
pub struct LogicAnalysisResult {
    pub root_causes: Vec<CausalConclusion>,
    pub suppressed_symptoms_count: usize,
    pub rules_fired: Vec<String>,
}

/// Forward-chaining deterministic deductive engine over observed deviations & profile links.
/// Distinguishes true Root Causes from Derived Downstream Symptoms and emits counterfactuals.
pub fn deduce_logical_analysis(
    deviations: &[Deviation],
    _proofs: &[ProofChain],
    profile: &CompanyBindingProfile,
) -> LogicAnalysisResult {
    if deviations.is_empty() {
        return LogicAnalysisResult {
            root_causes: vec![],
            suppressed_symptoms_count: 0,
            rules_fired: vec![],
        };
    }

    let mut root_causes: Vec<CausalConclusion> = Vec::new();
    let mut rules_fired: Vec<String> = Vec::new();
    let mut suppressed = 0usize;

    // Group deviations by entity deterministically (BTreeMap for stable ordering)
    let mut by_entity: BTreeMap<String, Vec<&Deviation>> = BTreeMap::new();
    for d in deviations {
        by_entity.entry(d.entity.clone()).or_default().push(d);
    }

    let mut rc_seq = 1usize;

    for (entity, mut devs) in by_entity {
        // Sort bottom-up by layer (lowest layer = physical/transport root)
        devs.sort_by_key(|d| d.layer);

        let has_conservation = devs.iter().any(|d| d.archetype == ArchetypeKind::FlowConservation);
        let has_state_fault = devs.iter().any(|d| d.archetype == ArchetypeKind::StateLifecycle);
        let has_spacetime = devs.iter().any(|d| d.archetype == ArchetypeKind::SpaceTimeContinuity);

        let distinct_layers: Vec<u8> = {
            let mut ls: Vec<u8> = devs.iter().map(|d| d.layer).collect();
            ls.dedup();
            ls
        };

        if distinct_layers.len() >= 2 {
            // Rule 1: Multi-layer causal propagation (lowest failing layer -> upstream symptoms)
            let root = devs[0];
            let symptoms: Vec<String> = devs[1..]
                .iter()
                .map(|s| format!("Layer {} ({:?}): {}", s.layer, s.archetype, s.observed))
                .collect();
            suppressed += symptoms.len();

            let path = devs
                .iter()
                .map(|d| format!("L{}({})", d.layer, d.adapter_id))
                .collect::<Vec<_>>()
                .join(" -> ");

            let rule_id = if has_conservation && has_state_fault && distinct_layers.len() >= 3 {
                "HORN_CAUSAL_STACK_3_LAYER".to_string()
            } else if has_conservation && has_state_fault {
                "HORN_SYSTEMIC_CONSERVATION_STATE_CONTRADICTION".to_string()
            } else {
                "HORN_CROSS_LAYER_PROPAGATION".to_string()
            };
            rules_fired.push(rule_id.clone());

            let premises: Vec<String> = devs
                .iter()
                .map(|d| format!("Fact(L{}, {}, {:?}: {} vs ideal {})", d.layer, d.adapter_id, d.archetype, d.observed, d.ideal))
                .collect();

            root_causes.push(CausalConclusion {
                id: format!("rc-{:03}", rc_seq),
                entity: entity.clone(),
                root_layer: root.layer,
                rule_id,
                conclusion: format!(
                    "Root Cause on {} at Layer {} ({:?}): {} — explains {} downstream symptom(s)",
                    entity, root.layer, root.archetype, root.observed, symptoms.len()
                ),
                premises,
                causal_path: path,
                derived_symptoms: symptoms,
                counterfactual: format!(
                    "If Layer {} ({}) on {} satisfied '{}', all {} higher-layer failure(s) along the drill-down path are explained away.",
                    root.layer, root.adapter_id, entity, root.ideal, devs.len() - 1
                ),
            });
            rc_seq += 1;
        } else {
            // Single-layer deduction
            let root = devs[0];
            let rule_id = if has_spacetime {
                "HORN_PHYSICAL_SPACETIME_IMPOSSIBILITY"
            } else if has_conservation && has_state_fault {
                "HORN_SYSTEMIC_CONTRADICTION"
            } else {
                "HORN_SINGLE_LAYER_INVARIANT_BREACH"
            };
            rules_fired.push(rule_id.into());

            root_causes.push(CausalConclusion {
                id: format!("rc-{:03}", rc_seq),
                entity: entity.clone(),
                root_layer: root.layer,
                rule_id: rule_id.into(),
                conclusion: format!(
                    "Deduced Root Fault on {} at Layer {} ({:?}): {}",
                    entity, root.layer, root.archetype, root.observed
                ),
                premises: vec![format!("Fact(L{}, {}, {} vs {})", root.layer, root.adapter_id, root.observed, root.ideal)],
                causal_path: format!("L{}({})", root.layer, root.adapter_id),
                derived_symptoms: vec![],
                counterfactual: format!(
                    "Restoring {} to '{}' eliminates this fault on {}.",
                    root.adapter_id, root.ideal, entity
                ),
            });
            rc_seq += 1;
        }
    }

    // Rule 2: Cross-Entity Blast Radius (multiple entities failing on same adapter + layer)
    let mut by_adapter: HashMap<(&str, u8), Vec<String>> = HashMap::new();
    for d in deviations {
        let entry = by_adapter.entry((d.adapter_id.as_str(), d.layer)).or_default();
        if !entry.contains(&d.entity) {
            entry.push(d.entity.clone());
        }
    }
    let mut adapter_keys: Vec<_> = by_adapter.keys().cloned().collect();
    adapter_keys.sort();
    for (adapter_id, layer) in adapter_keys {
        let ents = &by_adapter[&(adapter_id, layer)];
        if ents.len() >= 2 {
            rules_fired.push("HORN_SHARED_BLAST_RADIUS".into());
            root_causes.push(CausalConclusion {
                id: format!("rc-{:03}", rc_seq),
                entity: ents.join(", "),
                root_layer: layer,
                rule_id: "HORN_SHARED_BLAST_RADIUS".into(),
                conclusion: format!(
                    "Correlated Infrastructure Incident on {} (Layer {}): {} entities affected simultaneously",
                    adapter_id, layer, ents.len()
                ),
                premises: ents
                    .iter()
                    .map(|e| format!("Fault({}, {}, L{})", e, adapter_id, layer))
                    .collect(),
                causal_path: format!("SharedNode(L{}:{}) -> [{}]", layer, adapter_id, ents.join(", ")),
                derived_symptoms: vec![],
                counterfactual: format!(
                    "Shared dependency '{}' at Layer {} is a single common cause across {} entities (profile: {}).",
                    adapter_id, layer, ents.len(), profile.profile_id
                ),
            });
            rc_seq += 1;
        }
    }

    LogicAnalysisResult {
        root_causes,
        suppressed_symptoms_count: suppressed,
        rules_fired,
    }
}
