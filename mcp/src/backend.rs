//! Backend abstractions: the v1 CLI adapter and a mock for tests.

use std::collections::BTreeMap;
use std::io::{BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    pub fn success(stdout: impl Into<String>) -> Self {
        Self {
            code: 0,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    pub fn failure(code: i32, stderr: impl Into<String>) -> Self {
        Self {
            code,
            stdout: String::new(),
            stderr: stderr.into(),
        }
    }

    pub fn is_success(&self) -> bool {
        self.code == 0
    }
}

/// Абстракция над `appspec`. Позволяет заменить CLI на `appspec-core`
/// без изменения MCP-инструментов (ADR-001).
pub trait AppspecBackend: Send + Sync {
    fn run(&self, args: &[String], timeout: Duration) -> AppResult<CommandOutput>;

    /// Запуск с дополнительными env-переменными (repo profile/config).
    /// По умолчанию env игнорируется (mock).
    fn run_env(
        &self,
        args: &[String],
        timeout: Duration,
        _env: &[(String, String)],
    ) -> AppResult<CommandOutput> {
        self.run(args, timeout)
    }

    fn binary(&self) -> String;
}

// ===========================================================================
// CLI backend
// ===========================================================================

pub struct CliBackend {
    binary: String,
    cwd: Option<PathBuf>,
    extra_env: BTreeMap<String, String>,
    audit_file: Option<PathBuf>,
    audit_writes: bool,
}

impl CliBackend {
    pub fn from_config(cfg: &Config) -> Self {
        Self {
            binary: cfg.appspec.binary.clone(),
            cwd: cfg.appspec.cwd.clone(),
            extra_env: cfg.appspec.extra_env.clone(),
            audit_file: Some(cfg.agent.audit_file.clone()),
            audit_writes: cfg.policy.audit_writes,
        }
    }

    pub fn new(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            cwd: None,
            extra_env: BTreeMap::new(),
            audit_file: None,
            audit_writes: false,
        }
    }
}

impl AppspecBackend for CliBackend {
    fn run(&self, args: &[String], timeout: Duration) -> AppResult<CommandOutput> {
        self.run_env(args, timeout, &[])
    }

    fn run_env(
        &self,
        args: &[String],
        timeout: Duration,
        env: &[(String, String)],
    ) -> AppResult<CommandOutput> {
        let mut cmd = Command::new(&self.binary);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }
        for (k, v) in &self.extra_env {
            cmd.env(k, v);
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = run_with_timeout(cmd, timeout).map_err(|e| match e {
            AppError::Io(io) if io.kind() == std::io::ErrorKind::NotFound => AppError::Config(
                format!("appspec binary '{}' not found in PATH", self.binary),
            ),
            other => other,
        })?;
        if self.audit_writes && is_write_command(args) {
            if let Some(path) = &self.audit_file {
                let _ = crate::agent::audit(
                    path,
                    serde_json::json!({
                        "ts": crate::agent::now(),
                        "origin": "cli",
                        "binary": self.binary,
                        "argv": redact_argv(args),
                        "exit_code": out.code,
                        "stdout_bytes": out.stdout.len(),
                        "stderr_bytes": out.stderr.len(),
                    }),
                );
            }
        }
        Ok(out)
    }

    fn binary(&self) -> String {
        self.binary.clone()
    }
}

/// Запуск процесса с таймаутом и без deadlock на pipe-буферах.
fn run_with_timeout(mut cmd: Command, timeout: Duration) -> AppResult<CommandOutput> {
    let mut child = cmd.spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Cli("no stdout pipe".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::Cli("no stderr pipe".into()))?;

    let out_handle = std::thread::spawn(move || read_all(stdout));
    let err_handle = std::thread::spawn(move || read_all(stderr));

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::Timeout(timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(AppError::Io(e)),
        }
    };

    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    Ok(CommandOutput {
        code: status.code().unwrap_or(-1),
        stdout,
        stderr,
    })
}

fn read_all<R: Read>(reader: R) -> String {
    let mut buf = String::new();
    let mut reader = BufReader::new(reader);
    let _ = reader.read_to_string(&mut buf);
    buf
}

// ===========================================================================
// Mock backend
// ===========================================================================

pub type MockHandler = Arc<dyn Fn(&[String]) -> AppResult<CommandOutput> + Send + Sync>;

pub struct MockBackend {
    pub binary: String,
    pub handler: MockHandler,
}

impl MockBackend {
    pub fn new<F>(handler: F) -> Self
    where
        F: Fn(&[String]) -> AppResult<CommandOutput> + Send + Sync + 'static,
    {
        Self {
            binary: "appspec".into(),
            handler: Arc::new(handler),
        }
    }

    /// Простой backend: `--version` отвечает, остальное — пустой успех.
    pub fn version(version: &str) -> Self {
        let v = version.to_string();
        Self::new(move |args| {
            if args.iter().any(|a| a == "--version" || a == "-V") {
                Ok(CommandOutput::success(format!("appspec {v}\n")))
            } else {
                Ok(CommandOutput::success(""))
            }
        })
    }
}

impl AppspecBackend for MockBackend {
    fn run(&self, args: &[String], _timeout: Duration) -> AppResult<CommandOutput> {
        (self.handler)(args)
    }

    fn binary(&self) -> String {
        self.binary.clone()
    }
}

// ===========================================================================
// Helpers
// ===========================================================================

/// Классификация CLI-команд appspec: только изменяющие состояние попадают
/// в аудит.
pub fn is_write_command(args: &[String]) -> bool {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let sub = args.get(1).map(String::as_str).unwrap_or("");
    match cmd {
        "build" | "clean" | "run" | "stop" | "install" | "uninstall" | "ipfs-publish" => true,
        "bundle" => !matches!(sub, "check" | "ls" | "lock"),
        "repo" => matches!(
            sub,
            "add"
                | "add-bundle"
                | "sign"
                | "pull"
                | "publish"
                | "publish-index"
                | "gc"
                | "reindex"
                | "export-oci"
        ),
        "cache" => sub == "clean",
        _ => false,
    }
}

pub fn redact_argv(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut mask_next = false;
    for arg in args {
        if mask_next {
            out.push("***".into());
            mask_next = false;
            continue;
        }
        if matches!(
            arg.as_str(),
            "--token" | "--value" | "--token-file" | "--password" | "--api-key"
        ) {
            out.push(arg.clone());
            mask_next = true;
        } else if arg.starts_with("--token=")
            || arg.starts_with("--password=")
            || arg.starts_with("--api-key=")
        {
            out.push(
                arg.split_once('=')
                    .map(|(k, _)| format!("{k}=***"))
                    .unwrap_or_default(),
            );
        } else {
            out.push(arg.clone());
        }
    }
    out
}

pub fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|p| p.join(name).is_file()))
        .unwrap_or(false)
}

pub fn first_available(names: &[&str]) -> Option<String> {
    names.iter().find(|n| which(n)).map(|n| (*n).to_string())
}

/// Разбор `appspec --version`: возвращает строку версии без префикса.
pub fn parse_version(stdout: &str) -> Option<String> {
    stdout
        .split_whitespace()
        .last()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_backend_answers_version() {
        let b = MockBackend::version("0.6.35");
        let out = b
            .run(&["--version".into()], Duration::from_secs(1))
            .unwrap();
        assert_eq!(parse_version(&out.stdout).as_deref(), Some("0.6.35"));
    }

    #[test]
    fn write_commands_are_classified() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(is_write_command(&s(&["build", "a.appspec"])));
        assert!(is_write_command(&s(&["bundle", "build", "b.appspec"])));
        assert!(!is_write_command(&s(&["bundle", "check", "b.appspec"])));
        assert!(is_write_command(&s(&["repo", "add", "x.sif"])));
        assert!(!is_write_command(&s(&["repo", "ls", "--json"])));
        assert!(is_write_command(&s(&["cache", "clean"])));
        assert!(!is_write_command(&s(&["cache", "ls", "--json"])));
    }

    #[test]
    fn argv_secrets_are_redacted() {
        let out = redact_argv(&[
            "repo".into(),
            "push".into(),
            "--token".into(),
            "secret".into(),
            "--password=x".into(),
        ]);
        assert_eq!(out[2], "--token");
        assert_eq!(out[3], "***");
        assert_eq!(out[4], "--password=***");
    }

    #[test]
    fn failing_backend_is_reported() {
        let b = MockBackend::new(|_| Ok(CommandOutput::failure(2, "boom")));
        let out = b.run(&["check".into()], Duration::from_secs(1)).unwrap();
        assert!(!out.is_success());
        assert_eq!(out.code, 2);
    }
}
