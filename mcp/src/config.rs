//! Единый конфиг MCP-сервера.
//!
//! Discovery: `--config` / `APPSPEC_MCP_CONFIG` → XDG → `/etc` → defaults.
//! Приоритет: CLI > `APPSPEC_MCP__…` (`__` = вложенность) > TOML > defaults.
//! Конфиг читается один раз; неизвестные ключи и неверные типы — ошибка старта.
//! Секреты (`bearer_token`) не сериализуются в `config check`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const CONFIG_SCHEMA: u32 = 1;

// ===========================================================================
// Config root
// ===========================================================================

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Обязателен в файле; для defaults подставляется 1.
    pub schema: u32,
    #[serde(default)]
    pub mcp: Mcp,
    #[serde(default)]
    pub appspec: Appspec,
    #[serde(default)]
    pub repo: Repo,
    #[serde(default)]
    pub ollama: Ollama,
    #[serde(default)]
    pub agent: Agent,
    #[serde(default)]
    pub skills: Skills,
    #[serde(default)]
    pub jobs: Jobs,
    #[serde(default)]
    pub policy: Policy,
    /// Путь, из которого загружен конфиг (не сериализуется).
    #[serde(skip)]
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mcp {
    pub name: String,
    pub transports: Vec<String>,
    pub http_host: String,
    pub http_port: u16,
    pub http_path: String,
    pub bearer_token: Option<SecretSpec>,
    pub allowed_origins: Vec<String>,
    pub request_timeout_secs: u64,
    pub max_response_bytes: usize,
    pub log_level: String,
    pub log_format: String,
    pub redact: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appspec {
    pub binary: String,
    pub backend: String,
    pub cwd: Option<PathBuf>,
    pub allowed_roots: Vec<PathBuf>,
    pub engine: String,
    pub build_timeout_secs: u64,
    pub run_timeout_secs: u64,
    pub default_dry_run: bool,
    pub extra_env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Repo {
    pub server_config: Option<PathBuf>,
    pub client_config: Option<PathBuf>,
    pub default_profile: Option<String>,
    pub allowed_roots: Vec<PathBuf>,
    pub trusted_keys: Vec<PathBuf>,
    pub allow_unsigned: bool,
    pub http_timeout_secs: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ollama {
    pub enabled: bool,
    pub url: String,
    pub verify_on_start: bool,
    pub models: BTreeMap<String, String>,
    pub timeout_sec: u64,
    pub max_tokens: u32,
    pub temperature: f32,
    pub format: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Agent {
    pub enabled: bool,
    pub model: String,
    pub supports_tools: bool,
    pub max_rounds: usize,
    pub timeout_sec: u64,
    pub max_tool_result_bytes: usize,
    pub repeat_limit: usize,
    pub allow_write: bool,
    pub allowed_tools: Vec<String>,
    pub require_confirm: bool,
    pub state_dir: PathBuf,
    pub audit_file: PathBuf,
    pub untrusted_input: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Skills {
    pub enabled: bool,
    pub dirs: Vec<PathBuf>,
    pub expose_as_prompts: bool,
    pub expose_as_resources: bool,
    pub max_skill_bytes: usize,
    pub allow_workflow_skills: bool,
    pub network_egress: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Jobs {
    pub enabled: bool,
    pub state_dir: PathBuf,
}

impl Default for Jobs {
    fn default() -> Self {
        Self {
            enabled: true,
            state_dir: PathBuf::from("~/.local/state/appspec-mcp/jobs"),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub enable_write: bool,
    pub destructive_require_confirm: bool,
    pub allowed_roots: Vec<PathBuf>,
    pub command_allowlist: Vec<String>,
    pub audit_writes: bool,
}

/// Индирекция секрета: `plain` / `env` / `file`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum SecretSpec {
    Plain { value: String },
    Env { value: String },
    File { value: PathBuf },
}

impl SecretSpec {
    pub fn source_name(&self) -> &'static str {
        match self {
            Self::Plain { .. } => "plain",
            Self::Env { .. } => "env",
            Self::File { .. } => "file",
        }
    }

    pub fn resolve(&self) -> AppResult<String> {
        match self {
            Self::Plain { value } => Ok(value.clone()),
            Self::Env { value } => std::env::var(value)
                .map_err(|_| AppError::Config(format!("environment variable {value} is not set"))),
            Self::File { value } => std::fs::read_to_string(value)
                .map(|s| s.trim().to_string())
                .map_err(|e| AppError::Config(format!("reading {}: {e}", value.display()))),
        }
    }

    /// Безопасное представление для `config check`.
    pub fn summary(&self) -> serde_json::Value {
        let configured = self.resolve().map(|v| !v.is_empty()).unwrap_or(false);
        serde_json::json!({
            "source": self.source_name(),
            "configured": configured,
        })
    }
}

// ===========================================================================
// Defaults
// ===========================================================================

impl Default for Mcp {
    fn default() -> Self {
        Self {
            name: "appspec-mcp".into(),
            transports: vec!["stdio".into()],
            http_host: "127.0.0.1".into(),
            http_port: 8300,
            http_path: "/mcp".into(),
            bearer_token: None,
            allowed_origins: Vec::new(),
            request_timeout_secs: 300,
            max_response_bytes: 1_048_576,
            log_level: "info".into(),
            log_format: "text".into(),
            redact: vec![
                "token".into(),
                "password".into(),
                "secret".into(),
                "api_key".into(),
            ],
        }
    }
}

impl Default for Appspec {
    fn default() -> Self {
        Self {
            binary: "appspec".into(),
            backend: "cli".into(),
            cwd: None,
            allowed_roots: Vec::new(),
            engine: "auto".into(),
            build_timeout_secs: 3600,
            run_timeout_secs: 600,
            default_dry_run: true,
            extra_env: BTreeMap::new(),
        }
    }
}

impl Default for Repo {
    fn default() -> Self {
        Self {
            server_config: None,
            client_config: None,
            default_profile: None,
            allowed_roots: Vec::new(),
            trusted_keys: Vec::new(),
            allow_unsigned: false,
            http_timeout_secs: 30,
        }
    }
}

impl Default for Ollama {
    fn default() -> Self {
        Self {
            enabled: false,
            url: "http://127.0.0.1:11434".into(),
            verify_on_start: true,
            models: BTreeMap::new(),
            timeout_sec: 60,
            max_tokens: 4096,
            temperature: 0.2,
            format: "json".into(),
        }
    }
}

impl Default for Agent {
    fn default() -> Self {
        Self {
            enabled: false,
            model: "qwen2.5:7b".into(),
            supports_tools: true,
            max_rounds: 12,
            timeout_sec: 300,
            max_tool_result_bytes: 32_768,
            repeat_limit: 2,
            allow_write: false,
            allowed_tools: vec![
                "appspec_health".into(),
                "spec_*".into(),
                "repo_ls".into(),
                "repo_show".into(),
                "repo_search".into(),
                "build_plan".into(),
                "bundle_inspect".into(),
                "ps_list".into(),
            ],
            require_confirm: true,
            state_dir: PathBuf::from("~/.local/state/appspec-mcp/agents"),
            audit_file: PathBuf::from("~/.local/state/appspec-mcp/audit.jsonl"),
            untrusted_input: "delimit_and_warn".into(),
        }
    }
}

impl Default for Skills {
    fn default() -> Self {
        Self {
            enabled: true,
            dirs: vec![
                PathBuf::from("~/.config/appspec/mcp/skills"),
                PathBuf::from(".appspec/skills"),
            ],
            expose_as_prompts: true,
            expose_as_resources: true,
            max_skill_bytes: 262_144,
            allow_workflow_skills: false,
            network_egress: false,
        }
    }
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            enable_write: false,
            destructive_require_confirm: true,
            allowed_roots: Vec::new(),
            command_allowlist: vec!["appspec".into()],
            audit_writes: true,
        }
    }
}

// ===========================================================================
// Loading
// ===========================================================================

#[derive(Debug, Default, Clone)]
pub struct LoadOptions {
    pub path: Option<PathBuf>,
    pub http_host: Option<String>,
    pub http_port: Option<u16>,
    /// Пустой вектор — без override.
    pub transports: Vec<String>,
    pub enable_write: Option<bool>,
    pub log_level: Option<String>,
}

impl Config {
    /// Загрузить конфиг с учётом discovery, env и CLI-override.
    pub fn load(opts: &LoadOptions) -> AppResult<Self> {
        let explicit = opts
            .path
            .clone()
            .or_else(|| std::env::var_os("APPSPEC_MCP_CONFIG").map(PathBuf::from));

        let path = match explicit {
            Some(p) => {
                if !p.is_file() {
                    return Err(AppError::Config(format!(
                        "config file not found: {}",
                        p.display()
                    )));
                }
                Some(p)
            }
            None => discover_default_path(),
        };

        let mut value: toml::Value = match &path {
            Some(p) => {
                let text = std::fs::read_to_string(p)
                    .map_err(|e| AppError::Config(format!("reading {}: {e}", p.display())))?;
                toml::from_str(&text)
                    .map_err(|e| AppError::Config(format!("parsing {}: {e}", p.display())))?
            }
            None => {
                let mut t = toml::value::Table::new();
                t.insert("schema".into(), toml::Value::Integer(CONFIG_SCHEMA as i64));
                toml::Value::Table(t)
            }
        };

        if path.is_some() && value.get("schema").is_none() {
            return Err(AppError::Config(
                "schema is required (expected `schema = 1`)".into(),
            ));
        }

        apply_env_overrides(&mut value)?;
        apply_cli_overrides(&mut value, opts)?;

        let mut cfg: Config = value
            .try_into()
            .map_err(|e| AppError::Config(format!("invalid config: {e}")))?;
        cfg.config_path = path;
        cfg.normalize();
        cfg.validate()?;
        Ok(cfg)
    }

    fn normalize(&mut self) {
        self.appspec.cwd = self.appspec.cwd.as_ref().map(|p| expand_path(p));
        normalize_paths(&mut self.appspec.allowed_roots);
        self.repo.server_config = self.repo.server_config.as_ref().map(|p| expand_path(p));
        self.repo.client_config = self.repo.client_config.as_ref().map(|p| expand_path(p));
        normalize_paths(&mut self.repo.allowed_roots);
        normalize_paths(&mut self.repo.trusted_keys);
        self.agent.state_dir = expand_path(&self.agent.state_dir);
        self.agent.audit_file = expand_path(&self.agent.audit_file);
        self.jobs.state_dir = expand_path(&self.jobs.state_dir);
        normalize_paths(&mut self.skills.dirs);
        normalize_paths(&mut self.policy.allowed_roots);
    }

    pub fn validate(&self) -> AppResult<()> {
        if self.schema != CONFIG_SCHEMA {
            return Err(AppError::Config(format!(
                "unsupported schema {} (expected {CONFIG_SCHEMA})",
                self.schema
            )));
        }
        if self.mcp.transports.is_empty() {
            return Err(AppError::Config("mcp.transports must not be empty".into()));
        }
        for t in &self.mcp.transports {
            if t != "stdio" && t != "http" {
                return Err(AppError::Config(format!(
                    "unknown transport '{t}': expected 'stdio' or 'http'"
                )));
            }
        }
        if self.mcp.http_port == 0 {
            return Err(AppError::Config("mcp.http_port must be > 0".into()));
        }
        if !self.mcp.http_path.starts_with('/') {
            return Err(AppError::Config("mcp.http_path must start with '/'".into()));
        }
        if self.mcp.request_timeout_secs == 0 {
            return Err(AppError::Config(
                "mcp.request_timeout_secs must be > 0".into(),
            ));
        }
        if self.mcp.max_response_bytes == 0 {
            return Err(AppError::Config(
                "mcp.max_response_bytes must be > 0".into(),
            ));
        }
        if self.appspec.binary.trim().is_empty() {
            return Err(AppError::Config("appspec.binary must not be empty".into()));
        }
        if !matches!(self.appspec.backend.as_str(), "cli" | "lib") {
            return Err(AppError::Config(
                "appspec.backend must be 'cli' or 'lib'".into(),
            ));
        }
        if !matches!(
            self.appspec.engine.as_str(),
            "auto" | "buildah" | "podman" | "docker"
        ) {
            return Err(AppError::Config(
                "appspec.engine must be auto|buildah|podman|docker".into(),
            ));
        }
        if self.appspec.build_timeout_secs == 0 || self.appspec.run_timeout_secs == 0 {
            return Err(AppError::Config("appspec timeouts must be > 0".into()));
        }
        if self.repo.http_timeout_secs == 0 {
            return Err(AppError::Config(
                "repo.http_timeout_secs must be > 0".into(),
            ));
        }
        if self.ollama.enabled {
            if !self.ollama.url.starts_with("http://") && !self.ollama.url.starts_with("https://") {
                return Err(AppError::Config(
                    "ollama.url must start with http:// or https://".into(),
                ));
            }
            for role in ["planner", "explainer", "coder"] {
                let model = self
                    .ollama
                    .models
                    .get(role)
                    .map(String::as_str)
                    .unwrap_or("");
                if model.trim().is_empty() {
                    return Err(AppError::Config(format!(
                        "ollama.models.{role} is required when ollama.enabled = true"
                    )));
                }
            }
            if self.ollama.timeout_sec == 0 {
                return Err(AppError::Config("ollama.timeout_sec must be > 0".into()));
            }
            if self.ollama.max_tokens == 0 {
                return Err(AppError::Config("ollama.max_tokens must be > 0".into()));
            }
        }
        if self.agent.enabled {
            if self.agent.model.trim().is_empty() {
                return Err(AppError::Config("agent.model must not be empty".into()));
            }
            if self.agent.max_rounds == 0 {
                return Err(AppError::Config("agent.max_rounds must be > 0".into()));
            }
            if self.agent.timeout_sec == 0 {
                return Err(AppError::Config("agent.timeout_sec must be > 0".into()));
            }
            if self.agent.repeat_limit == 0 {
                return Err(AppError::Config("agent.repeat_limit must be > 0".into()));
            }
            if self.agent.untrusted_input == "trust" {
                return Err(AppError::Config(
                    "agent.untrusted_input must not be 'trust'".into(),
                ));
            }
        }
        if self.skills.enabled && self.skills.max_skill_bytes == 0 {
            return Err(AppError::Config(
                "skills.max_skill_bytes must be > 0".into(),
            ));
        }
        if self.policy.command_allowlist.is_empty() {
            return Err(AppError::Config(
                "policy.command_allowlist must not be empty".into(),
            ));
        }
        Ok(())
    }

    pub fn has_transport(&self, name: &str) -> bool {
        self.mcp.transports.iter().any(|t| t == name)
    }

    pub fn bearer_token(&self) -> Option<String> {
        self.mcp
            .bearer_token
            .as_ref()
            .and_then(|s| s.resolve().ok())
            .filter(|s| !s.is_empty())
    }

    /// Санитизированное представление без секретов.
    pub fn sanitized(&self) -> serde_json::Value {
        serde_json::json!({
            "config_path": self.config_path.as_ref().map(|p| p.display().to_string()),
            "schema": self.schema,
            "mcp": {
                "name": self.mcp.name,
                "transports": self.mcp.transports,
                "http_host": self.mcp.http_host,
                "http_port": self.mcp.http_port,
                "http_path": self.mcp.http_path,
                "bearer_token": self.mcp.bearer_token.as_ref().map(SecretSpec::summary),
                "request_timeout_secs": self.mcp.request_timeout_secs,
                "max_response_bytes": self.mcp.max_response_bytes,
                "log_level": self.mcp.log_level,
                "log_format": self.mcp.log_format,
            },
            "appspec": {
                "binary": self.appspec.binary,
                "backend": self.appspec.backend,
                "cwd": self.appspec.cwd.as_ref().map(|p| p.display().to_string()),
                "allowed_roots": paths_json(&self.appspec.allowed_roots),
                "engine": self.appspec.engine,
                "build_timeout_secs": self.appspec.build_timeout_secs,
                "run_timeout_secs": self.appspec.run_timeout_secs,
                "default_dry_run": self.appspec.default_dry_run,
            },
            "repo": {
                "server_config": self.repo.server_config.as_ref().map(|p| p.display().to_string()),
                "client_config": self.repo.client_config.as_ref().map(|p| p.display().to_string()),
                "default_profile": self.repo.default_profile,
                "allowed_roots": paths_json(&self.repo.allowed_roots),
                "trusted_keys": paths_json(&self.repo.trusted_keys),
                "allow_unsigned": self.repo.allow_unsigned,
                "http_timeout_secs": self.repo.http_timeout_secs,
            },
            "ollama": {
                "enabled": self.ollama.enabled,
                "url": self.ollama.url,
                "verify_on_start": self.ollama.verify_on_start,
                "models": self.ollama.models,
                "timeout_sec": self.ollama.timeout_sec,
                "max_tokens": self.ollama.max_tokens,
                "temperature": self.ollama.temperature,
                "format": self.ollama.format,
            },
            "agent": {
                "enabled": self.agent.enabled,
                "model": self.agent.model,
                "supports_tools": self.agent.supports_tools,
                "max_rounds": self.agent.max_rounds,
                "timeout_sec": self.agent.timeout_sec,
                "repeat_limit": self.agent.repeat_limit,
                "allow_write": self.agent.allow_write,
                "allowed_tools": self.agent.allowed_tools,
                "require_confirm": self.agent.require_confirm,
                "state_dir": self.agent.state_dir.display().to_string(),
                "audit_file": self.agent.audit_file.display().to_string(),
                "untrusted_input": self.agent.untrusted_input,
            },
            "skills": {
                "enabled": self.skills.enabled,
                "dirs": paths_json(&self.skills.dirs),
                "expose_as_prompts": self.skills.expose_as_prompts,
                "expose_as_resources": self.skills.expose_as_resources,
                "max_skill_bytes": self.skills.max_skill_bytes,
                "allow_workflow_skills": self.skills.allow_workflow_skills,
            },
            "jobs": {
                "enabled": self.jobs.enabled,
                "state_dir": self.jobs.state_dir.display().to_string(),
            },
            "policy": {
                "enable_write": self.policy.enable_write,
                "destructive_require_confirm": self.policy.destructive_require_confirm,
                "allowed_roots": paths_json(&self.policy.allowed_roots),
                "command_allowlist": self.policy.command_allowlist,
                "audit_writes": self.policy.audit_writes,
            },
        })
    }
}

// ===========================================================================
// Discovery and overrides
// ===========================================================================

fn discover_default_path() -> Option<PathBuf> {
    let xdg = dirs::config_dir()
        .map(|d| d.join("appspec/mcp.toml"))
        .filter(|p| p.is_file());
    if xdg.is_some() {
        return xdg;
    }
    let etc = PathBuf::from("/etc/appspec/mcp.toml");
    if etc.is_file() {
        return Some(etc);
    }
    None
}

fn apply_env_overrides(root: &mut toml::Value) -> AppResult<()> {
    let prefix = "APPSPEC_MCP__";
    let mut vars: Vec<(String, String)> = std::env::vars()
        .filter_map(|(k, v)| k.strip_prefix(prefix).map(|r| (r.to_string(), v)))
        .collect();
    vars.sort();
    for (rest, raw) in vars {
        let path: Vec<String> = rest
            .split("__")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect();
        if path.is_empty() {
            continue;
        }
        let table = root
            .as_table_mut()
            .ok_or_else(|| AppError::Config("config root must be a TOML table".into()))?;
        insert_path(table, &path, parse_env_value(&raw))?;
    }
    Ok(())
}

fn apply_cli_overrides(root: &mut toml::Value, opts: &LoadOptions) -> AppResult<()> {
    let mut overrides: Vec<(Vec<String>, toml::Value)> = Vec::new();
    if let Some(v) = &opts.http_host {
        overrides.push((
            vec!["mcp".into(), "http_host".into()],
            toml::Value::String(v.clone()),
        ));
    }
    if let Some(v) = opts.http_port {
        overrides.push((
            vec!["mcp".into(), "http_port".into()],
            toml::Value::Integer(v as i64),
        ));
    }
    if !opts.transports.is_empty() {
        overrides.push((
            vec!["mcp".into(), "transports".into()],
            toml::Value::Array(
                opts.transports
                    .iter()
                    .map(|s| toml::Value::String(s.clone()))
                    .collect(),
            ),
        ));
    }
    if let Some(v) = opts.enable_write {
        overrides.push((
            vec!["policy".into(), "enable_write".into()],
            toml::Value::Boolean(v),
        ));
    }
    if let Some(v) = &opts.log_level {
        overrides.push((
            vec!["mcp".into(), "log_level".into()],
            toml::Value::String(v.clone()),
        ));
    }
    for (path, value) in overrides {
        let table = root
            .as_table_mut()
            .ok_or_else(|| AppError::Config("config root must be a TOML table".into()))?;
        insert_path(table, &path, value)?;
    }
    Ok(())
}

fn insert_path(
    table: &mut toml::value::Table,
    path: &[String],
    value: toml::Value,
) -> AppResult<()> {
    if path.len() == 1 {
        table.insert(path[0].clone(), value);
        return Ok(());
    }
    let entry = table
        .entry(path[0].clone())
        .or_insert_with(|| toml::Value::Table(toml::value::Table::new()));
    match entry.as_table_mut() {
        Some(t) => insert_path(t, &path[1..], value),
        None => Err(AppError::Config(format!(
            "cannot override non-table key '{}'",
            path[0]
        ))),
    }
}

fn parse_env_value(raw: &str) -> toml::Value {
    let t = raw.trim();
    if t == "true" {
        return toml::Value::Boolean(true);
    }
    if t == "false" {
        return toml::Value::Boolean(false);
    }
    if let Ok(i) = t.parse::<i64>() {
        return toml::Value::Integer(i);
    }
    if let Ok(f) = t.parse::<f64>() {
        return toml::Value::Float(f);
    }
    if t.contains(',') {
        return toml::Value::Array(
            t.split(',')
                .map(|s| toml::Value::String(s.trim().to_string()))
                .collect(),
        );
    }
    toml::Value::String(t.to_string())
}

// ===========================================================================
// Helpers
// ===========================================================================

pub fn expand_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    } else if s == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    path.to_path_buf()
}

fn normalize_paths(paths: &mut [PathBuf]) {
    for p in paths.iter_mut() {
        *p = expand_path(p);
    }
}

fn paths_json(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| p.display().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_value_parsing() {
        assert!(matches!(
            parse_env_value("true"),
            toml::Value::Boolean(true)
        ));
        assert!(matches!(
            parse_env_value("8300"),
            toml::Value::Integer(8300)
        ));
        match parse_env_value("stdio,http") {
            toml::Value::Array(a) => assert_eq!(a.len(), 2),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn secret_summary_never_leaks_value() {
        let s = SecretSpec::Plain {
            value: "top-secret".into(),
        };
        let v = s.summary();
        assert_eq!(v["source"], "plain");
        assert_eq!(v["configured"], true);
        assert!(!v.to_string().contains("top-secret"));
    }

    #[test]
    fn defaults_are_valid() {
        let cfg = Config {
            schema: CONFIG_SCHEMA,
            mcp: Mcp::default(),
            appspec: Appspec::default(),
            repo: Repo::default(),
            ollama: Ollama::default(),
            agent: Agent::default(),
            skills: Skills::default(),
            jobs: Jobs::default(),
            policy: Policy::default(),
            config_path: None,
        };
        cfg.validate().unwrap();
    }
}
