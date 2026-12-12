//! Ошибки MCP-сервера и их представление для клиента.

use rmcp::model::{CallToolResult, ContentBlock};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("config: {0}")]
    Config(String),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("appspec CLI: {0}")]
    Cli(String),
    #[error("appspec timed out after {0}s")]
    Timeout(u64),
    #[error("write operations are disabled (policy.enable_write = false)")]
    WriteDisabled,
    #[error("destructive operation requires confirm = true")]
    ConfirmRequired,
    #[error("path is outside allowed roots: {0}")]
    PathNotAllowed(String),
    #[error("tool is not allowed: {0}")]
    ToolNotAllowed(String),
    #[error("Ollama is disabled in config")]
    OllamaDisabled,
    #[error("Ollama: {0}")]
    Ollama(String),
    #[error("skill not found: {0}")]
    SkillNotFound(String),
    #[error("invalid skill: {0}")]
    SkillInvalid(String),
    #[error("agent is disabled in config")]
    AgentDisabled,
    #[error("agent limit reached: {0}")]
    AgentLimit(String),
    #[error("agent cancelled")]
    AgentCancelled,
    #[error("agent is awaiting confirmation (action {0})")]
    AgentAwaitConfirm(String),
    #[error("IO: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
}

impl AppError {
    /// Стабильный код ошибки для структурированного ответа инструмента.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Config(_) => "APPSPEC_CONFIG",
            Self::BadRequest(_) => "APPSPEC_BAD_REQUEST",
            Self::Cli(_) => "APPSPEC_CLI",
            Self::Timeout(_) => "APPSPEC_TIMEOUT",
            Self::WriteDisabled => "APPSPEC_WRITE_DISABLED",
            Self::ConfirmRequired => "APPSPEC_CONFIRM_REQUIRED",
            Self::PathNotAllowed(_) => "APPSPEC_PATH_NOT_ALLOWED",
            Self::ToolNotAllowed(_) => "APPSPEC_TOOL_NOT_ALLOWED",
            Self::OllamaDisabled => "OLLAMA_DISABLED",
            Self::Ollama(_) => "OLLAMA_ERROR",
            Self::SkillNotFound(_) => "SKILL_NOT_FOUND",
            Self::SkillInvalid(_) => "SKILL_INVALID",
            Self::AgentDisabled => "AGENT_DISABLED",
            Self::AgentLimit(_) => "AGENT_LIMIT",
            Self::AgentCancelled => "AGENT_CANCELLED",
            Self::AgentAwaitConfirm(_) => "AGENT_AWAIT_CONFIRM",
            Self::Io(_) => "APPSPEC_IO",
            Self::Json(_) => "APPSPEC_JSON",
        }
    }

    pub fn to_tool_result(&self) -> CallToolResult {
        let payload = serde_json::json!({
            "error": self.code(),
            "reason": self.to_string(),
        });
        CallToolResult::error(vec![ContentBlock::text(
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| self.to_string()),
        )])
    }
}

impl rmcp::handler::server::tool::IntoCallToolResult for AppError {
    fn into_call_tool_result(
        self,
    ) -> std::result::Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        Ok(self.to_tool_result().into())
    }
}

pub type AppResult<T> = std::result::Result<T, AppError>;

/// Псевдоним для внутренних модулей.
pub type Result<T> = AppResult<T>;

pub fn ok_json(value: &serde_json::Value) -> CallToolResult {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    CallToolResult::success(vec![ContentBlock::text(text)])
}

pub fn ok_text(text: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(text.into())])
}

/// `isError=true` с произвольным JSON-телом (диагностика без потери структуры).
pub fn error_payload(value: serde_json::Value) -> CallToolResult {
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
    CallToolResult::error(vec![ContentBlock::text(text)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        assert_eq!(AppError::WriteDisabled.code(), "APPSPEC_WRITE_DISABLED");
        assert_eq!(
            AppError::PathNotAllowed("x".into()).code(),
            "APPSPEC_PATH_NOT_ALLOWED"
        );
        assert_eq!(AppError::OllamaDisabled.code(), "OLLAMA_DISABLED");
        assert_eq!(AppError::AgentCancelled.code(), "AGENT_CANCELLED");
    }
}
