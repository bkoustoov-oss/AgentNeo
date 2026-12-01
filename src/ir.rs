use crate::nlu::ParsedNeeds;
use crate::types::{ArchetypeBinding, CompanyBindingProfile, ReasoningMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum IrOp {
    Fetch {
        adapter_id: String,
        entity_filter: Option<String>,
        window_minutes: Option<u64>,
        limit: usize,
    },
    FilterFields {
        adapter_id: String,
        allowed_fields: Vec<String>,
    },
    BindArchetype {
        binding: ArchetypeBinding,
    },
    DrillDownLayer {
        from_layer: u8,
        to_layer: u8,
        to_adapter: String,
        join_key: String,
        max_depth: u8,
    },
    EmitOutput {
        mode: ReasoningMode,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPlan {
    pub profile_id: String,
    pub mode: ReasoningMode,
    pub ops: Vec<IrOp>,
}

pub fn compile_plan(
    needs: &ParsedNeeds,
    profile: &CompanyBindingProfile,
    routed_adapters: &[String],
    accessible_fields_by_adapter: &[(String, Vec<String>)],
) -> ExecutionPlan {
    let mut ops = Vec::new();

    for adapter_id in routed_adapters {
        ops.push(IrOp::Fetch {
            adapter_id: adapter_id.clone(),
            entity_filter: needs.entity_filter.clone(),
            window_minutes: needs.window_minutes,
            limit: needs.limit,
        });

        if let Some((_, fields)) = accessible_fields_by_adapter.iter().find(|(id, _)| id == adapter_id) {
            ops.push(IrOp::FilterFields {
                adapter_id: adapter_id.clone(),
                allowed_fields: fields.clone(),
            });
        }
    }

    if needs.mode == ReasoningMode::Anomaly {
        for ab in &profile.archetypes {
            if routed_adapters.contains(&ab.adapter_id) {
                ops.push(IrOp::BindArchetype { binding: ab.clone() });
            }
        }
        for link in &profile.drill_down_links {
            if routed_adapters.iter().any(|a| {
                profile.archetypes.iter().any(|ab| &ab.adapter_id == a && ab.layer == link.from_layer)
            }) {
                ops.push(IrOp::DrillDownLayer {
                    from_layer: link.from_layer,
                    to_layer: link.to_layer,
                    to_adapter: link.to_adapter.clone(),
                    join_key: link.join_key.clone(),
                    max_depth: 2,
                });
            }
        }
    }

    ops.push(IrOp::EmitOutput { mode: needs.mode });

    ExecutionPlan {
        profile_id: profile.profile_id.clone(),
        mode: needs.mode,
        ops,
    }
}
