use crate::nlu::ParsedNeeds;
use crate::types::{ArchetypeBinding, CompanyBindingProfile, JoinStrategy, ReasoningMode, TimeWindow};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum IrOp {
    Fetch {
        adapter_id: String,
        dialect: String,
        entity_filter: Option<String>,
        time_window: Option<TimeWindow>,
        limit: usize,
        emitted_sql: String,
    },
    FilterFields {
        adapter_id: String,
        allowed_fields: Vec<String>,
    },
    JoinPlan {
        strategy: JoinStrategy,
        left_adapter: String,
        right_adapter: String,
        join_key: String,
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
    pub sql_emitted: Vec<String>,
}

pub fn emit_dialect_sql(
    adapter_id: &str,
    dialect: &str,
    fields: &[String],
    entity_filter: Option<&str>,
    time_window: Option<&TimeWindow>,
    limit: usize,
) -> String {
    let cols = if fields.is_empty() { "*".to_string() } else { fields.join(", ") };
    let mut clauses = Vec::new();
    if let Some(ent) = entity_filter {
        clauses.push(format!("entity_key = '{}'", ent.replace('\'', "''")));
    }
    if let Some(tw) = time_window {
        clauses.push(format!("ts BETWEEN '{}' AND '{}'", tw.from, tw.to));
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    };
    match dialect {
        "bigquery" => format!("SELECT {} FROM `dataset.{}`{} LIMIT {}", cols, adapter_id, where_sql, limit),
        "clickhouse" => format!("SELECT {} FROM {}{} LIMIT {} FORMAT JSONEachRow", cols, adapter_id, where_sql, limit),
        "mysql" => format!("SELECT {} FROM `{}`{} LIMIT {}", cols, adapter_id, where_sql, limit),
        "api_bridge" => format!("WATCH {} ({}{}) LIMIT {}", adapter_id, if clauses.is_empty() { "all".into() } else { clauses.join(" AND ") }, "", limit),
        _ => format!("SELECT {} FROM {}{} LIMIT {}", cols, adapter_id, where_sql, limit),
    }
}

pub fn compile_plan(
    needs: &ParsedNeeds,
    profile: &CompanyBindingProfile,
    routed_adapters: &[String],
    adapter_dialects: &[(String, String)],
    accessible_fields_by_adapter: &[(String, Vec<String>)],
) -> ExecutionPlan {
    let mut ops = Vec::new();
    let mut sql_emitted = Vec::new();

    for adapter_id in routed_adapters {
        let dialect = adapter_dialects
            .iter()
            .find(|(id, _)| id == adapter_id)
            .map(|(_, d)| d.clone())
            .unwrap_or_else(|| "postgres".into());
        let fields = accessible_fields_by_adapter
            .iter()
            .find(|(id, _)| id == adapter_id)
            .map(|(_, f)| f.clone())
            .unwrap_or_default();

        let sql = emit_dialect_sql(
            adapter_id,
            &dialect,
            &fields,
            needs.entity_filter.as_deref(),
            needs.time_window.as_ref(),
            needs.limit,
        );
        sql_emitted.push(sql.clone());

        ops.push(IrOp::Fetch {
            adapter_id: adapter_id.clone(),
            dialect,
            entity_filter: needs.entity_filter.clone(),
            time_window: needs.time_window.clone(),
            limit: needs.limit,
            emitted_sql: sql,
        });

        ops.push(IrOp::FilterFields {
            adapter_id: adapter_id.clone(),
            allowed_fields: fields,
        });
    }

    if routed_adapters.len() > 1 {
        ops.push(IrOp::JoinPlan {
            strategy: JoinStrategy::StagedSemiJoin { key_cap: 100_000 },
            left_adapter: routed_adapters[0].clone(),
            right_adapter: routed_adapters[1].clone(),
            join_key: profile
                .drill_down_links
                .first()
                .map(|l| l.join_key.clone())
                .unwrap_or_else(|| "entity".into()),
        });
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
        sql_emitted,
    }
}
