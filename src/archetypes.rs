use crate::types::{ArchetypeBinding, ArchetypeKind, Deviation, ProofChain, Row};
use serde_json::Value;

fn get_str(row: &Row, key: &str) -> String {
    row.get(key)
        .and_then(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| "unknown".into())
}

fn get_f64(row: &Row, key: &str) -> Option<f64> {
    row.get(key).and_then(|v| match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse::<f64>().ok(),
        _ => None,
    })
}

fn median(vals: &mut [f64]) -> f64 {
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = vals.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2.0
    }
}

/// Evaluates an Otto-Cycle Archetype against observed rows deterministically.
pub fn evaluate_archetype(
    binding: &ArchetypeBinding,
    rows: &[Row],
) -> (Vec<Deviation>, Vec<ProofChain>) {
    match binding.archetype {
        ArchetypeKind::StateLifecycle => eval_state_lifecycle(binding, rows),
        ArchetypeKind::BaselineEnvelope => eval_baseline_envelope(binding, rows),
        ArchetypeKind::FlowConservation => eval_flow_conservation(binding, rows),
        ArchetypeKind::SpaceTimeContinuity => eval_space_time(binding, rows),
    }
}

fn eval_state_lifecycle(
    binding: &ArchetypeBinding,
    rows: &[Row],
) -> (Vec<Deviation>, Vec<ProofChain>) {
    let mut devs = Vec::new();
    let mut proofs = Vec::new();
    let entity_col = binding.role_map.get("entity").map(String::as_str).unwrap_or("entity");
    let state_col = binding.role_map.get("state").map(String::as_str).unwrap_or("state");
    let latency_col = binding.role_map.get("duration_ms").map(String::as_str).unwrap_or("duration_ms");
    let max_ms = *binding.tolerances.get("max_duration_ms").unwrap_or(&500.0);

    for row in rows {
        let entity = get_str(row, entity_col);
        let state = get_str(row, state_col);
        let dur = get_f64(row, latency_col).unwrap_or(0.0);

        let bad_state = !binding.allowed_states.is_empty()
            && !binding.allowed_states.iter().any(|s| s.eq_ignore_ascii_case(&state));
        let slow = dur > max_ms;

        if bad_state || slow {
            let ideal = if bad_state {
                format!("Allowed states: {:?}", binding.allowed_states)
            } else {
                format!("Step duration <= {:.0} ms", max_ms)
            };
            let observed = format!("state='{}', duration={:.0} ms", state, dur);
            let tol = format!("max_duration_ms={:.0}", max_ms);
            let conclusion = if bad_state && slow {
                format!("Lifecycle violation & timeout on {} (Layer {})", entity, binding.layer)
            } else if bad_state {
                format!("Invalid lifecycle state '{}' on {} (Layer {})", state, entity, binding.layer)
            } else {
                format!("Lifecycle SLA/timeout breach on {} ({:.0}ms > {:.0}ms)", entity, dur, max_ms)
            };

            devs.push(Deviation {
                archetype: ArchetypeKind::StateLifecycle,
                layer: binding.layer,
                adapter_id: binding.adapter_id.clone(),
                entity: entity.clone(),
                ideal: ideal.clone(),
                observed: observed.clone(),
                tolerance: tol,
                severity: if bad_state { "high".into() } else { "medium".into() },
            });
            proofs.push(ProofChain {
                premise_ideal: ideal,
                premise_observed: observed,
                rule: "Archetype::StateLifecycle".into(),
                conclusion,
                layer: binding.layer,
                entity,
            });
        }
    }
    (devs, proofs)
}

fn eval_baseline_envelope(
    binding: &ArchetypeBinding,
    rows: &[Row],
) -> (Vec<Deviation>, Vec<ProofChain>) {
    let mut devs = Vec::new();
    let mut proofs = Vec::new();
    let entity_col = binding.role_map.get("entity").map(String::as_str).unwrap_or("entity");
    let metric_col = binding.role_map.get("metric").map(String::as_str).unwrap_or("value");
    let k = *binding.tolerances.get("mad_k").unwrap_or(&3.0);

    let values: Vec<f64> = rows.iter().filter_map(|r| get_f64(r, metric_col)).collect();
    if values.len() < 3 {
        return (devs, proofs);
    }

    let med = median(&mut values.clone());
    let mut abs_devs: Vec<f64> = values.iter().map(|v| (v - med).abs()).collect();
    let mad = median(&mut abs_devs).max(1.0);
    let upper = med + k * mad;

    for row in rows {
        if let Some(val) = get_f64(row, metric_col) {
            if val > upper {
                let entity = get_str(row, entity_col);
                let ideal = format!("Historical baseline median={:.1} (upper={:.1})", med, upper);
                let observed = format!("{}={:.1}", metric_col, val);
                let conclusion = format!(
                    "Baseline envelope spike on {}: {:.1} > {:.1} ({}x MAD)",
                    entity, val, upper, k
                );
                devs.push(Deviation {
                    archetype: ArchetypeKind::BaselineEnvelope,
                    layer: binding.layer,
                    adapter_id: binding.adapter_id.clone(),
                    entity: entity.clone(),
                    ideal: ideal.clone(),
                    observed: observed.clone(),
                    tolerance: format!("mad_k={:.1}", k),
                    severity: "high".into(),
                });
                proofs.push(ProofChain {
                    premise_ideal: ideal,
                    premise_observed: observed,
                    rule: "Archetype::BaselineEnvelope (Median + k*MAD)".into(),
                    conclusion,
                    layer: binding.layer,
                    entity,
                });
            }
        }
    }
    (devs, proofs)
}

fn eval_flow_conservation(
    binding: &ArchetypeBinding,
    rows: &[Row],
) -> (Vec<Deviation>, Vec<ProofChain>) {
    let mut devs = Vec::new();
    let mut proofs = Vec::new();
    let entity_col = binding.role_map.get("entity").map(String::as_str).unwrap_or("entity");
    let in_col = binding.role_map.get("flow_in").map(String::as_str).unwrap_or("flow_in");
    let out_col = binding.role_map.get("flow_out").map(String::as_str).unwrap_or("flow_out");
    let max_loss_pct = *binding.tolerances.get("max_loss_pct").unwrap_or(&5.0);

    for row in rows {
        if let (Some(fin), Some(fout)) = (get_f64(row, in_col), get_f64(row, out_col)) {
            if fin <= 0.0 {
                continue;
            }
            let loss_pct = ((fin - fout).abs() / fin) * 100.0;
            if loss_pct > max_loss_pct {
                let entity = get_str(row, entity_col);
                let ideal = format!("Flow conservation: {} ≈ {} (max loss {:.1}%)", in_col, out_col, max_loss_pct);
                let observed = format!("{}={:.0}, {}={:.0} (delta {:.1}%)", in_col, fin, out_col, fout, loss_pct);
                let conclusion = format!(
                    "Flow conservation breach on {} (Layer {}): {:.1}% discrepancy",
                    entity, binding.layer, loss_pct
                );
                devs.push(Deviation {
                    archetype: ArchetypeKind::FlowConservation,
                    layer: binding.layer,
                    adapter_id: binding.adapter_id.clone(),
                    entity: entity.clone(),
                    ideal: ideal.clone(),
                    observed: observed.clone(),
                    tolerance: format!("max_loss_pct={:.1}%", max_loss_pct),
                    severity: "high".into(),
                });
                proofs.push(ProofChain {
                    premise_ideal: ideal,
                    premise_observed: observed,
                    rule: "Archetype::FlowConservation".into(),
                    conclusion,
                    layer: binding.layer,
                    entity,
                });
            }
        }
    }
    (devs, proofs)
}

fn eval_space_time(
    binding: &ArchetypeBinding,
    rows: &[Row],
) -> (Vec<Deviation>, Vec<ProofChain>) {
    let mut devs = Vec::new();
    let mut proofs = Vec::new();
    let entity_col = binding.role_map.get("entity").map(String::as_str).unwrap_or("entity");
    let dist_col = binding.role_map.get("distance_km").map(String::as_str).unwrap_or("distance_km");
    let dt_col = binding.role_map.get("delta_min").map(String::as_str).unwrap_or("delta_min");
    let max_kmh = *binding.tolerances.get("max_speed_kmh").unwrap_or(&120.0);

    for row in rows {
        if let (Some(d), Some(dt_min)) = (get_f64(row, dist_col), get_f64(row, dt_col)) {
            if dt_min <= 0.0 {
                continue;
            }
            let speed = d / (dt_min / 60.0);
            if speed > max_kmh {
                let entity = get_str(row, entity_col);
                let ideal = format!("Physical travel speed <= {:.0} km/h", max_kmh);
                let observed = format!("{:.1} km in {:.1} min ({:.0} km/h)", d, dt_min, speed);
                let conclusion = format!(
                    "Space-Time impossibility on {}: {:.0} km/h exceeds {:.0} km/h",
                    entity, speed, max_kmh
                );
                devs.push(Deviation {
                    archetype: ArchetypeKind::SpaceTimeContinuity,
                    layer: binding.layer,
                    adapter_id: binding.adapter_id.clone(),
                    entity: entity.clone(),
                    ideal: ideal.clone(),
                    observed: observed.clone(),
                    tolerance: format!("max_speed_kmh={:.0}", max_kmh),
                    severity: "critical".into(),
                });
                proofs.push(ProofChain {
                    premise_ideal: ideal,
                    premise_observed: observed,
                    rule: "Archetype::SpaceTimeContinuity".into(),
                    conclusion,
                    layer: binding.layer,
                    entity,
                });
            }
        }
    }
    (devs, proofs)
}
