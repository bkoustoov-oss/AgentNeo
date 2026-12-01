use crate::types::{ClarifyOption, ReasoningMode};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentScore {
    pub intent: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedNeeds {
    pub intent: String,
    pub mode: ReasoningMode,
    pub entity_filter: Option<String>,
    pub target_layer: Option<u8>,
    pub window_minutes: Option<u64>,
    pub limit: usize,
    pub tokens: Vec<String>,
    pub matched_concepts: Vec<String>,
    pub scores: Vec<IntentScore>,
}

#[derive(Debug, Clone)]
pub enum NluOutcome {
    Ok(ParsedNeeds),
    Clarify {
        prompt: String,
        options: Vec<ClarifyOption>,
        tokens: Vec<String>,
    },
    Reject {
        reason: String,
        nearest: Vec<String>,
        tokens: Vec<String>,
    },
}

const THRESHOLD: f64 = 0.8;
const MARGIN: f64 = 0.2;

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let mut dp = vec![vec![0; b_chars.len() + 1]; a_chars.len() + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, val) in dp[0].iter_mut().enumerate() {
        *val = j;
    }
    for i in 1..=a_chars.len() {
        for j in 1..=b_chars.len() {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    dp[a_chars.len()][b_chars.len()]
}

fn is_protected_literal(tok: &str) -> bool {
    tok.chars().any(|c| c.is_ascii_digit()) || tok.contains('.') || tok.contains(':')
}

pub fn normalize_tokens(question: &str, vocab: &[&str]) -> Vec<String> {
    let fillers = ["please", "can", "you", "show", "me", "the", "i", "want", "to", "know", "a", "an", "for", "of", "in", "on"];
    let cleaned: String = question
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '.' || c == ':' || c == '-' || c == '_' || c.is_whitespace() { c } else { ' ' })
        .collect();

    cleaned
        .split_whitespace()
        .filter(|t| !fillers.contains(t))
        .map(|tok| {
            if is_protected_literal(tok) || tok.len() < 4 || vocab.contains(&tok) {
                return tok.to_string();
            }
            let mut best: Option<(&str, usize)> = None;
            for &word in vocab {
                let d = levenshtein(tok, word);
                if d <= 2 && best.map_or(true, |(_, bd)| d < bd) {
                    best = Some((word, d));
                }
            }
            best.map(|(w, _)| w.to_string()).unwrap_or_else(|| tok.to_string())
        })
        .collect()
}

pub fn parse_question(
    question: &str,
    default_mode: ReasoningMode,
    domain_aliases: &HashMap<String, Vec<String>>,
    known_entities: &[String],
    session_prefs: &HashMap<String, String>,
) -> NluOutcome {
    let base_vocab = [
        "anomaly", "anomalies", "check", "audit", "trace", "explain", "why", "latency",
        "packet", "packets", "layer", "traffic", "order", "orders", "delivery", "courier",
        "call", "tower", "msisdn", "status", "health", "top", "list", "all", "last",
        "minutes", "hours", "flow", "drop", "drops", "sla", "breach", "timeout", "compare",
    ];
    let tokens = normalize_tokens(question, &base_vocab);
    if tokens.is_empty() {
        return NluOutcome::Reject {
            reason: "Empty or filler-only question.".into(),
            nearest: vec![
                "Check anomalies over the last 60 minutes".into(),
                "Audit traces for <entity>".into(),
            ],
            tokens,
        };
    }

    let mut concepts: Vec<String> = Vec::new();
    for tok in &tokens {
        match tok.as_str() {
            "anomaly" | "anomalies" | "breach" | "drop" | "drops" | "timeout" | "why" | "spike" => {
                concepts.push("ANOMALY_SCAN".into());
            }
            "audit" | "trace" | "explain" | "list" | "status" | "show" | "all" => {
                concepts.push("AUDIT_QUERY".into());
            }
            "top" | "highest" | "most" => concepts.push("TOP_N".into()),
            _ => {}
        }
        for (concept, aliases) in domain_aliases {
            if aliases.iter().any(|a| a.eq_ignore_ascii_case(tok)) {
                concepts.push(concept.clone());
            }
        }
    }

    // Score intents deterministically
    let mut scores_map: HashMap<&str, f64> = HashMap::new();
    scores_map.insert("ANOMALY_INVESTIGATION", 0.0);
    scores_map.insert("AUDIT_TRACE_QUERY", 0.0);
    scores_map.insert("TOP_N_SUMMARY", 0.0);

    for c in &concepts {
        match c.as_str() {
            "ANOMALY_SCAN" => *scores_map.get_mut("ANOMALY_INVESTIGATION").unwrap() += 1.2,
            "AUDIT_QUERY" => *scores_map.get_mut("AUDIT_TRACE_QUERY").unwrap() += 1.0,
            "TOP_N" => *scores_map.get_mut("TOP_N_SUMMARY").unwrap() += 1.1,
            _ => {
                *scores_map.get_mut("ANOMALY_INVESTIGATION").unwrap() += 0.35;
                *scores_map.get_mut("AUDIT_TRACE_QUERY").unwrap() += 0.35;
            }
        }
    }

    if concepts.is_empty() && tokens.iter().any(|t| known_entities.iter().any(|e| e.eq_ignore_ascii_case(t))) {
        *scores_map.get_mut("AUDIT_TRACE_QUERY").unwrap() += 0.9;
    }

    let mut ranked: Vec<IntentScore> = scores_map
        .into_iter()
        .map(|(k, v)| IntentScore { intent: k.into(), score: v })
        .collect();
    ranked.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());

    if ranked[0].score < THRESHOLD {
        return NluOutcome::Reject {
            reason: format!("No deterministic intent matched (top score {:.2} < {:.2}).", ranked[0].score, THRESHOLD),
            nearest: vec![
                "Check anomalies in the last 60 minutes".into(),
                "Audit trace for <entity_id>".into(),
                "Top 5 <metric>".into(),
            ],
            tokens,
        };
    }

    // Ambiguity check unless resolved by session preference or explicit mode
    if (ranked[0].score - ranked[1].score) < MARGIN && !session_prefs.contains_key("intent_disambig") {
        return NluOutcome::Clarify {
            prompt: "Your request matches multiple deterministic intents. Which mode do you want?".into(),
            options: vec![
                ClarifyOption {
                    id: "opt_anomaly".into(),
                    label: "Run Anomaly & Otto-Cycle Proof Scan".into(),
                    slot: "intent_disambig".into(),
                    value: "ANOMALY_INVESTIGATION".into(),
                },
                ClarifyOption {
                    id: "opt_audit".into(),
                    label: "Run Audit Query & Execution Trace".into(),
                    slot: "intent_disambig".into(),
                    value: "AUDIT_TRACE_QUERY".into(),
                },
            ],
            tokens,
        };
    }

    let chosen_intent = if (ranked[0].score - ranked[1].score) < MARGIN {
        session_prefs.get("intent_disambig").cloned().unwrap_or_else(|| ranked[0].intent.clone())
    } else {
        ranked[0].intent.clone()
    };

    let mode = if chosen_intent == "ANOMALY_INVESTIGATION" {
        ReasoningMode::Anomaly
    } else if tokens.iter().any(|t| t == "anomaly" || t == "anomalies") {
        ReasoningMode::Anomaly
    } else {
        default_mode
    };

    // Extract entity filter (IP, order ID, msisdn, etc.)
    let mut entity_filter = None;
    for tok in &tokens {
        if let Some(m) = known_entities.iter().find(|e| e.eq_ignore_ascii_case(tok)) {
            entity_filter = Some(m.clone());
            break;
        }
        if is_protected_literal(tok) && !tok.chars().all(|c| c.is_ascii_digit()) {
            entity_filter = Some(tok.clone());
            break;
        }
    }

    // Extract OSI/hierarchy layer ("layer 4", "l4", "l7")
    let layer_re = Regex::new(r"(?i)\b(?:layer|l)\s*([1-7])\b").unwrap();
    let target_layer = layer_re
        .captures(question)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u8>().ok());

    // Extract time window ("last 30 minutes", "last 2 hours")
    let win_re = Regex::new(r"(?i)\blast\s+(\d+)\s+(minute|minutes|min|hour|hours|hr|hrs)\b").unwrap();
    let window_minutes = win_re.captures(question).and_then(|c| {
        let n = c.get(1)?.as_str().parse::<u64>().ok()?;
        let unit = c.get(2)?.as_str().to_lowercase();
        if unit.starts_with("hour") || unit.starts_with("hr") {
            Some(n * 60)
        } else {
            Some(n)
        }
    });

    // Extract limit ("top 5")
    let top_re = Regex::new(r"(?i)\btop\s+(\d+)\b").unwrap();
    let limit = top_re
        .captures(question)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<usize>().ok())
        .unwrap_or(50);

    NluOutcome::Ok(ParsedNeeds {
        intent: chosen_intent,
        mode,
        entity_filter,
        target_layer,
        window_minutes,
        limit,
        tokens,
        matched_concepts: concepts,
        scores: ranked,
    })
}
