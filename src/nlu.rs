use crate::types::{ClarifyOption, GazetteerCandidate, ReasoningMode, RenderMode, TimeWindow};
use chrono::{Datelike, Duration, Utc};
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
    pub render_mode: RenderMode,
    pub entity_filter: Option<String>,
    pub resolved_column: Option<String>,
    pub target_layer: Option<u8>,
    pub time_window: Option<TimeWindow>,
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

fn drop_doubled_consonant(stem: &str) -> String {
    let bytes = stem.as_bytes();
    if bytes.len() >= 3 {
        let last = bytes[bytes.len() - 1];
        let prev = bytes[bytes.len() - 2];
        if last == prev && matches!(last, b'b' | b'd' | b'g' | b'm' | b'n' | b'p' | b'r' | b't') {
            return stem[..stem.len() - 1].to_string();
        }
    }
    stem.to_string()
}

/// Deterministic domain lemmatizer: irregular table + English morphological suffix rules.
pub fn lemmatize(tok: &str) -> String {
    match tok {
        "called" | "calling" | "dialled" | "spoke" => return "call".into(),
        "traces" | "traced" | "tracing" => return "trace".into(),
        "routes" | "routed" | "routing" => return "route".into(),
        "probes" | "probed" | "probing" => return "probe".into(),
        "parses" | "parsed" | "parsing" => return "parse".into(),
        "spikes" | "spiked" | "spiking" => return "spike".into(),
        "failed" | "failing" | "failures" => return "fail".into(),
        "statuses" => return "status".into(),
        _ => {}
    }
    if tok.len() > 5 && tok.ends_with("ing") {
        let stem = &tok[..tok.len() - 3];
        return drop_doubled_consonant(stem);
    }
    if tok.len() > 4 && tok.ends_with("ied") {
        return format!("{}y", &tok[..tok.len() - 3]);
    }
    if tok.len() > 4 && tok.ends_with("ed") {
        let stem = &tok[..tok.len() - 2];
        return drop_doubled_consonant(stem);
    }
    if tok.len() > 4 && tok.ends_with("ies") {
        return format!("{}y", &tok[..tok.len() - 3]);
    }
    if tok.len() > 4
        && (tok.ends_with("sses")
            || tok.ends_with("shes")
            || tok.ends_with("ches")
            || tok.ends_with("xes")
            || tok.ends_with("zes"))
    {
        return tok[..tok.len() - 2].to_string();
    }
    if tok.len() > 3
        && tok.ends_with('s')
        && !tok.ends_with("ss")
        && !tok.ends_with("us")
        && !tok.ends_with("is")
    {
        return tok[..tok.len() - 1].to_string();
    }
    tok.to_string()
}

pub fn normalize_tokens(question: &str, vocab: &[&str]) -> Vec<String> {
    let fillers = [
        "please", "can", "you", "show", "me", "the", "i", "want", "to", "know", "a", "an",
        "for", "of", "in", "on", "about",
    ];
    let cleaned: String = question
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == ':' || c == '-' || c == '_' || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();

    cleaned
        .split_whitespace()
        .filter(|t| !fillers.contains(t))
        .map(|tok| {
            if is_protected_literal(tok) || tok.len() < 4 {
                return tok.to_string();
            }
            let lem = lemmatize(tok);
            if vocab.contains(&lem.as_str()) {
                return lem;
            }
            if vocab.contains(&tok) {
                return tok.to_string();
            }
            let mut best: Option<(&str, usize)> = None;
            for &word in vocab {
                let d = levenshtein(&lem, word);
                if d <= 2 && best.map_or(true, |(_, bd)| d < bd) {
                    best = Some((word, d));
                }
            }
            best.map(|(w, _)| w.to_string()).unwrap_or(lem)
        })
        .collect()
}

/// Deterministic Time Grammar (§2.5 of architecture).
pub fn parse_time(question: &str) -> Option<TimeWindow> {
    let q = question.to_lowercase();
    let now = Utc::now();

    let between_re = Regex::new(r"between\s+([0-9]{4}-[0-9]{2}-[0-9]{2})\s+and\s+([0-9]{4}-[0-9]{2}-[0-9]{2})").unwrap();
    if let Some(c) = between_re.captures(&q) {
        return Some(TimeWindow {
            from: c[1].to_string(),
            to: c[2].to_string(),
            label: format!("between {} and {}", &c[1], &c[2]),
        });
    }

    let last_n_re = Regex::new(
        r"(?:last|past)\s+(\d+)\s*(m|min|mins|minute|minutes|h|hr|hrs|hour|hours|d|day|days|w|wk|wks|week|weeks|month|months)\b",
    )
    .unwrap();
    if let Some(c) = last_n_re.captures(&q) {
        if let Ok(n) = c[1].parse::<i64>() {
            let unit = &c[2];
            let dur = if unit.starts_with('w') {
                Duration::weeks(n)
            } else if unit.starts_with("month") {
                Duration::days(n * 30)
            } else if unit.starts_with('d') {
                Duration::days(n)
            } else if unit.starts_with('h') {
                Duration::hours(n)
            } else {
                Duration::minutes(n)
            };
            return Some(TimeWindow {
                from: (now - dur).to_rfc3339(),
                to: now.to_rfc3339(),
                label: format!("last {} {}", n, unit),
            });
        }
    }

    let past_unit_re = Regex::new(r"\b(last|past|this)\s+(hour|day|week|month|quarter)\b").unwrap();
    if let Some(c) = past_unit_re.captures(&q) {
        let qual = &c[1];
        let unit = &c[2];
        if unit == "quarter" {
            let m = now.month();
            let q_idx = (m - 1) / 3;
            let start_m = if qual == "last" || qual == "past" {
                if q_idx == 0 { 10 } else { (q_idx - 1) * 3 + 1 }
            } else {
                q_idx * 3 + 1
            };
            let year = if (qual == "last" || qual == "past") && q_idx == 0 {
                now.year() - 1
            } else {
                now.year()
            };
            return Some(TimeWindow {
                from: format!("{:04}-{:02}-01", year, start_m),
                to: now.to_rfc3339(),
                label: format!("{} quarter", qual),
            });
        }
        let dur = match unit {
            "hour" => Duration::hours(1),
            "day" => Duration::days(1),
            "week" => Duration::weeks(1),
            _ => Duration::days(30),
        };
        return Some(TimeWindow {
            from: (now - dur).to_rfc3339(),
            to: now.to_rfc3339(),
            label: format!("{} {}", qual, unit),
        });
    }

    let month_year_re = Regex::new(
        r"\bin\s+(january|february|march|april|may|june|july|august|september|october|november|december)\s+(\d{4})\b",
    )
    .unwrap();
    if let Some(c) = month_year_re.captures(&q) {
        let month_num = match &c[1] {
            "january" => 1, "february" => 2, "march" => 3, "april" => 4,
            "may" => 5, "june" => 6, "july" => 7, "august" => 8,
            "september" => 9, "october" => 10, "november" => 11, _ => 12,
        };
        if let Ok(year) = c[2].parse::<i32>() {
            let last_day = match month_num {
                2 => if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) { 29 } else { 28 },
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            return Some(TimeWindow {
                from: format!("{:04}-{:02}-01T00:00:00Z", year, month_num),
                to: format!("{:04}-{:02}-{:02}T23:59:59Z", year, month_num, last_day),
                label: format!("in {} {}", &c[1], year),
            });
        }
    }

    let since_re = Regex::new(r"(?:since|after)\s+([0-9]{4}-[0-9]{2}-[0-9]{2})").unwrap();
    if let Some(c) = since_re.captures(&q) {
        return Some(TimeWindow {
            from: c[1].to_string(),
            to: now.to_rfc3339(),
            label: format!("since {}", &c[1]),
        });
    }

    if q.contains("yesterday") {
        let y = (now - Duration::days(1)).format("%Y-%m-%d").to_string();
        return Some(TimeWindow {
            from: format!("{}T00:00:00Z", y),
            to: format!("{}T23:59:59Z", y),
            label: "yesterday".into(),
        });
    }
    if q.contains("today") {
        let t = now.format("%Y-%m-%d").to_string();
        return Some(TimeWindow {
            from: format!("{}T00:00:00Z", t),
            to: now.to_rfc3339(),
            label: "today".into(),
        });
    }

    None
}

/// Gazetteer disambiguation (§4.1): returns Ok(Some((value, column))), Ok(None), or Err(ClarifyOptions) on tie.
pub fn resolve_gazetteer(
    tokens: &[String],
    gazetteer: &[GazetteerCandidate],
    intent: &str,
    session_prefs: &HashMap<String, String>,
) -> Result<Option<(String, String)>, Vec<ClarifyOption>> {
    for tok in tokens {
        let matches: Vec<&GazetteerCandidate> = gazetteer
            .iter()
            .filter(|g| g.value.eq_ignore_ascii_case(tok))
            .collect();
        if matches.is_empty() {
            continue;
        }
        let pref_key = format!("gaz:{}", tok.to_lowercase());
        if let Some(chosen_col) = session_prefs.get(&pref_key) {
            return Ok(Some((tok.clone(), chosen_col.clone())));
        }
        if matches.len() == 1 {
            return Ok(Some((matches[0].value.clone(), matches[0].column.clone())));
        }

        let mut scored: Vec<(&GazetteerCandidate, f64)> = matches
            .iter()
            .map(|c| {
                let mut s = c.base_score;
                if c.compat.iter().any(|x| x == "*" || x == intent) {
                    s += 0.5;
                }
                if tokens.iter().any(|t| t.eq_ignore_ascii_case(&c.kind)) {
                    s += 0.6; // adjacent cue boost
                }
                (*c, s)
            })
            .collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

        if (scored[0].1 - scored[1].1).abs() < 0.05 {
            let opts = scored
                .into_iter()
                .take(3)
                .enumerate()
                .map(|(idx, (c, _))| ClarifyOption {
                    id: format!("gaz_opt_{}", idx),
                    label: format!("{} '{}' (column: {})", c.kind, c.value, c.column),
                    slot: pref_key.clone(),
                    value: c.column.clone(),
                })
                .collect();
            return Err(opts);
        }
        return Ok(Some((scored[0].0.value.clone(), scored[0].0.column.clone())));
    }
    Ok(None)
}

pub fn parse_question(
    question: &str,
    default_mode: ReasoningMode,
    default_render: RenderMode,
    domain_aliases: &HashMap<String, Vec<String>>,
    known_entities: &[String],
    gazetteer: &[GazetteerCandidate],
    session_prefs: &HashMap<String, String>,
) -> NluOutcome {
    let base_vocab = [
        "anomaly", "check", "audit", "trace", "explain", "why", "latency",
        "packet", "layer", "traffic", "order", "delivery", "courier",
        "call", "tower", "msisdn", "status", "health", "top", "list", "all", "last",
        "minute", "hour", "day", "flow", "drop", "sla", "breach", "timeout", "compare",
        "map", "plot", "chart", "trend", "summary", "table", "invoice", "payment",
        "warehouse", "inventory", "fail", "spike", "region", "zone", "north",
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
            "anomaly" | "breach" | "drop" | "timeout" | "why" | "spike" | "fail" => {
                concepts.push("ANOMALY_SCAN".into());
            }
            "audit" | "trace" | "explain" | "list" | "status" | "show" | "all" => {
                concepts.push("AUDIT_QUERY".into());
            }
            "top" | "highest" | "most" => concepts.push("TOP_N".into()),
            "trend" | "chart" => concepts.push("TREND".into()),
            "map" | "plot" => concepts.push("RENDER_MAP".into()),
            _ => {}
        }
        for (concept, aliases) in domain_aliases {
            if aliases.iter().any(|a| a.eq_ignore_ascii_case(tok)) {
                concepts.push(concept.clone());
            }
        }
    }

    let mut scores_map: HashMap<&str, f64> = HashMap::new();
    scores_map.insert("ANOMALY_INVESTIGATION", 0.0);
    scores_map.insert("AUDIT_TRACE_QUERY", 0.0);
    scores_map.insert("TOP_N_SUMMARY", 0.0);

    for c in &concepts {
        match c.as_str() {
            "ANOMALY_SCAN" => *scores_map.get_mut("ANOMALY_INVESTIGATION").unwrap() += 1.2,
            "AUDIT_QUERY" => *scores_map.get_mut("AUDIT_TRACE_QUERY").unwrap() += 1.0,
            "TOP_N" => *scores_map.get_mut("TOP_N_SUMMARY").unwrap() += 1.1,
            "TREND" | "RENDER_MAP" => *scores_map.get_mut("AUDIT_TRACE_QUERY").unwrap() += 0.9,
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
                "Plot <entity_id> on a map".into(),
            ],
            tokens,
        };
    }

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

    // Gazetteer tie resolution
    let (gaz_entity, resolved_column) = match resolve_gazetteer(&tokens, gazetteer, &chosen_intent, session_prefs) {
        Ok(Some((val, col))) => (Some(val), Some(col)),
        Ok(None) => (None, None),
        Err(options) => {
            return NluOutcome::Clarify {
                prompt: "Ambiguous entity/term matched multiple columns. Which did you mean?".into(),
                options,
                tokens,
            };
        }
    };

    let mode = if chosen_intent == "ANOMALY_INVESTIGATION" || tokens.iter().any(|t| t == "anomaly") {
        ReasoningMode::Anomaly
    } else {
        default_mode
    };

    let render_mode = if tokens.iter().any(|t| t == "map" || t == "plot") {
        RenderMode::Map
    } else if tokens.iter().any(|t| t == "chart" || t == "trend") {
        RenderMode::Chart
    } else if tokens.iter().any(|t| t == "summary") {
        RenderMode::Summary
    } else if tokens.iter().any(|t| t == "table") {
        RenderMode::Table
    } else {
        default_render
    };

    let mut entity_filter = gaz_entity;
    if entity_filter.is_none() {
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
    }

    let layer_re = Regex::new(r"(?i)\b(?:layer|l)\s*([1-7])\b").unwrap();
    let target_layer = layer_re
        .captures(question)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u8>().ok());

    let time_window = parse_time(question);

    let top_re = Regex::new(r"(?i)\btop\s+(\d+)\b").unwrap();
    let limit = top_re
        .captures(question)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<usize>().ok())
        .unwrap_or(50);

    NluOutcome::Ok(ParsedNeeds {
        intent: chosen_intent,
        mode,
        render_mode,
        entity_filter,
        resolved_column,
        target_layer,
        time_window,
        limit,
        tokens,
        matched_concepts: concepts,
        scores: ranked,
    })
}
