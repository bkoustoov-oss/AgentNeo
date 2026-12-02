use crate::types::Clearance;
use axum::http::{HeaderMap, StatusCode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Principal {
    pub user_id: String,
    pub clearance: Clearance,
}

#[derive(Debug, Clone, Default)]
pub struct AuthRegistry {
    pub enabled: bool,
    pub tokens: HashMap<String, Principal>,
}

impl AuthRegistry {
    pub fn from_env_and_args(api_token: Option<String>, role_tokens: Vec<String>) -> Self {
        let mut reg = Self::default();

        if let Some(tok) = api_token.or_else(|| std::env::var("AGENTNEO_API_KEY").ok()) {
            let t = tok.trim().to_string();
            if !t.is_empty() {
                reg.enable_token(t, "admin".into(), Clearance::Restricted);
            }
        }

        let env_roles = std::env::var("AGENTNEO_TOKENS").ok();
        let mut all_roles = role_tokens;
        if let Some(raw) = env_roles {
            all_roles.extend(raw.split(',').map(|s| s.trim().to_string()));
        }

        for spec in all_roles {
            if spec.is_empty() {
                continue;
            }
            let parts: Vec<&str> = spec.split(':').collect();
            if parts.len() == 3 {
                let clr = match parts[2].to_lowercase().as_str() {
                    "restricted" => Clearance::Restricted,
                    "internal" => Clearance::Internal,
                    _ => Clearance::Public,
                };
                reg.enable_token(parts[0].trim().into(), parts[1].trim().into(), clr);
            } else if parts.len() == 2 {
                let clr = match parts[1].to_lowercase().as_str() {
                    "restricted" => Clearance::Restricted,
                    "internal" => Clearance::Internal,
                    _ => Clearance::Public,
                };
                reg.enable_token(parts[0].trim().into(), "api-user".into(), clr);
            }
        }

        reg
    }

    pub fn enable_token(&mut self, token: String, user_id: String, clearance: Clearance) {
        self.tokens.insert(token, Principal { user_id, clearance });
        self.enabled = true;
    }

    pub fn authenticate(&self, headers: &HeaderMap) -> Result<Principal, (StatusCode, &'static str)> {
        if !self.enabled {
            return Ok(Principal {
                user_id: "local-dev".into(),
                clearance: Clearance::Internal,
            });
        }

        let extracted = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| {
                let trimmed = s.trim();
                if trimmed.len() > 7
                    && trimmed[..6].eq_ignore_ascii_case("bearer")
                    && trimmed.as_bytes()[6].is_ascii_whitespace()
                {
                    Some(trimmed[7..].trim().to_string())
                } else {
                    None
                }
            })
            .or_else(|| {
                headers
                    .get("x-agentneo-key")
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.trim().to_string())
            });

        match extracted.and_then(|tok| self.tokens.get(&tok).cloned()) {
            Some(principal) => Ok(principal),
            None => Err((
                StatusCode::UNAUTHORIZED,
                "Unauthorized: missing or invalid API token (use Authorization: Bearer <token> or X-AgentNeo-Key)",
            )),
        }
    }
}
