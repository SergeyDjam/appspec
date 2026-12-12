//! Состояние агентского режима: прогоны, события, подтверждения, аудит.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Running,
    AwaitingConfirmation,
    Completed,
    Failed,
    Cancelled,
    Limit,
}

impl AgentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::AwaitingConfirmation => "awaiting_confirmation",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Limit => "limit",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentEvent {
    pub ts: u64,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingAction {
    pub action_id: String,
    pub tool: String,
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRun {
    pub id: String,
    pub goal: String,
    pub model: String,
    pub status: AgentStatus,
    pub rounds: usize,
    pub created: u64,
    pub updated: u64,
    pub messages: Vec<Value>,
    pub events: Vec<AgentEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl AgentRun {
    pub fn new(goal: &str, model: &str) -> Self {
        let now = now();
        Self {
            id: format!("agent-{}-{}", std::process::id(), now),
            goal: goal.to_string(),
            model: model.to_string(),
            status: AgentStatus::Running,
            rounds: 0,
            created: now,
            updated: now,
            messages: Vec::new(),
            events: Vec::new(),
            pending: None,
            final_text: None,
            error: None,
        }
    }

    pub fn path(dir: &Path, id: &str) -> PathBuf {
        dir.join(format!("{id}.json"))
    }

    pub fn save(&mut self, dir: &Path) -> AppResult<()> {
        self.updated = now();
        std::fs::create_dir_all(dir)?;
        let path = Self::path(dir, &self.id);
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_vec_pretty(self)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load(dir: &Path, id: &str) -> AppResult<Self> {
        let path = Self::path(dir, id);
        let text = std::fs::read_to_string(&path)
            .map_err(|_| AppError::BadRequest(format!("agent run not found: {id}")))?;
        serde_json::from_str(&text)
            .map_err(|e| AppError::BadRequest(format!("invalid agent state {id}: {e}")))
    }

    pub fn event(
        &mut self,
        kind: &str,
        tool: Option<&str>,
        args: Option<&Value>,
        note: Option<&str>,
    ) {
        self.events.push(AgentEvent {
            ts: now(),
            kind: kind.to_string(),
            tool: tool.map(|s| s.to_string()),
            args: args.map(redact),
            note: note.map(|s| s.to_string()),
        });
        // Ограничиваем историю событий, чтобы state не разрастался.
        if self.events.len() > 500 {
            let cut = self.events.len() - 500;
            self.events.drain(0..cut);
        }
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({"id": self.id}))
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn new_action_id() -> String {
    format!("act-{}", now())
}

pub fn result_hash(text: &str) -> String {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Маскировать секреты в аргументах аудита и событиях.
pub fn redact(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                let lower = k.to_ascii_lowercase();
                if lower.contains("token")
                    || lower.contains("password")
                    || lower.contains("secret")
                    || lower.contains("api_key")
                {
                    out.insert(k.clone(), Value::String("***".into()));
                } else {
                    out.insert(k.clone(), redact(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact).collect()),
        other => other.clone(),
    }
}

/// Дописать строку в audit.jsonl.
pub fn audit(path: &Path, line: Value) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{}", serde_json::to_string(&line)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_secret_keys() {
        let v = json!({"token": "abc", "nested": {"password": "x", "ok": 1}});
        let r = redact(&v);
        assert_eq!(r["token"], "***");
        assert_eq!(r["nested"]["password"], "***");
        assert_eq!(r["nested"]["ok"], 1);
    }

    #[test]
    fn state_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut run = AgentRun::new("build demo", "m");
        run.event("info", None, None, Some("started"));
        run.save(dir.path()).unwrap();
        let loaded = AgentRun::load(dir.path(), &run.id).unwrap();
        assert_eq!(loaded.goal, "build demo");
        assert_eq!(loaded.events.len(), 1);
    }
}
