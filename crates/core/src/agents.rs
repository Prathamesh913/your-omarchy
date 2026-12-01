use std::collections::BTreeMap;

use serde::Deserialize;

use crate::paths::Paths;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Agent {
    pub name: String,
    pub active_days: u32,
    pub prompts: u64,
    pub sessions: u64,
    pub tokens: u64,
    /// Heaviest model by token volume: (name, tokens).
    pub top_model: Option<(String, u64)>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Agents {
    /// Busiest first.
    pub all: Vec<Agent>,
}

impl Agents {
    pub fn busiest(&self) -> Option<&Agent> {
        self.all.first()
    }

    pub fn total_tokens(&self) -> u64 {
        self.all.iter().map(|a| a.tokens).sum()
    }

    pub fn active_agents(&self) -> usize {
        self.all.len()
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Usage {
    id: String,
    name: String,
    active_days: u32,
    total_prompts: u64,
    total_sessions: u64,
    model_usage: BTreeMap<String, TokenCounts>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct TokenCounts {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_input_tokens: u64,
    cache_creation_input_tokens: u64,
}

impl TokenCounts {
    fn total(&self) -> u64 {
        self.input_tokens
            + self.output_tokens
            + self.cache_read_input_tokens
            + self.cache_creation_input_tokens
    }
}

pub fn collect(paths: &Paths) -> Agents {
    let mut all = Vec::new();
    let Ok(entries) = std::fs::read_dir(paths.agent_usage_dir()) else {
        return Agents::default();
    };

    for entry in entries.flatten() {
        let Ok(raw) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        if let Some(agent) = parse_one(&raw) {
            all.push(agent);
        }
    }

    all.sort_by(|a, b| b.tokens.cmp(&a.tokens).then(b.prompts.cmp(&a.prompts)));
    Agents { all }
}

fn parse_one(raw: &str) -> Option<Agent> {
    let usage = serde_json::from_str::<Usage>(raw).ok()?;
    let tokens: u64 = usage.model_usage.values().map(TokenCounts::total).sum();
    if tokens == 0 && usage.total_prompts == 0 && usage.active_days == 0 {
        return None;
    }

    let top_model = usage
        .model_usage
        .iter()
        .map(|(name, counts)| (name.clone(), counts.total()))
        .max_by_key(|(_, tokens)| *tokens)
        .filter(|(_, tokens)| *tokens > 0);

    Some(Agent {
        name: if usage.name.is_empty() {
            usage.id
        } else {
            usage.name
        },
        active_days: usage.active_days,
        prompts: usage.total_prompts,
        sessions: usage.total_sessions,
        tokens,
        top_model,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_active_agents_and_drops_empty_ones() {
        let busy = r#"{"id":"opencode","name":"OpenCode","activeDays":58,"totalPrompts":1404,
            "totalSessions":255,"modelUsage":{"gpt-5.6-luna":{"inputTokens":100,"outputTokens":20,
            "cacheReadInputTokens":50,"cacheCreationInputTokens":0}}}"#;
        let idle = r#"{"id":"codex","name":"Codex","activeDays":0,"totalPrompts":0,"totalSessions":0,"modelUsage":{}}"#;

        let agent = parse_one(busy).unwrap();
        assert_eq!(agent.name, "OpenCode");
        assert_eq!(agent.tokens, 170);
        assert_eq!(agent.top_model.unwrap().0, "gpt-5.6-luna");
        assert!(parse_one(idle).is_none());
    }
}
