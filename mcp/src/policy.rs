//! Единая политика: write-gate, confirm-gate, песочница путей, allowlist.

use std::path::{Path, PathBuf};

use crate::config::{expand_path, Config};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Read,
    Write,
    Destructive,
    /// Экспорт/запись результата в файл без изменения репозитория.
    Export,
}

#[derive(Debug, Clone)]
pub struct Policy {
    pub enable_write: bool,
    pub destructive_require_confirm: bool,
    pub allowed_roots: Vec<PathBuf>,
    pub command_allowlist: Vec<String>,
    pub audit_writes: bool,
}

impl Policy {
    pub fn from_config(cfg: &Config) -> Self {
        let mut allowed_roots = cfg.policy.allowed_roots.clone();
        for r in &cfg.appspec.allowed_roots {
            if !allowed_roots.contains(r) {
                allowed_roots.push(r.clone());
            }
        }
        Self {
            enable_write: cfg.policy.enable_write,
            destructive_require_confirm: cfg.policy.destructive_require_confirm,
            allowed_roots: allowed_roots.into_iter().map(|p| expand_path(&p)).collect(),
            command_allowlist: cfg.policy.command_allowlist.clone(),
            audit_writes: cfg.policy.audit_writes,
        }
    }

    /// Проверить гейт. `Export` разрешён без `enable_write`, но путь всё равно
    /// проверяется отдельно.
    pub fn authorize(&self, gate: Gate, confirm: bool) -> AppResult<()> {
        match gate {
            Gate::Read | Gate::Export => Ok(()),
            Gate::Write | Gate::Destructive => {
                if !self.enable_write {
                    return Err(AppError::WriteDisabled);
                }
                if self.destructive_require_confirm && !confirm {
                    return Err(AppError::ConfirmRequired);
                }
                Ok(())
            }
        }
    }

    pub fn command_allowed(&self, binary: &str) -> bool {
        let name = Path::new(binary)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(binary);
        self.command_allowlist.iter().any(|a| a == name)
    }

    /// Каноникализировать путь и проверить его против `allowed_roots`.
    /// Пустой список корней разрешает любые пути (с предупреждением в health).
    pub fn resolve_path(&self, path: &Path) -> AppResult<PathBuf> {
        let expanded = expand_path(path);
        let absolute = if expanded.is_absolute() {
            expanded
        } else {
            std::env::current_dir()?.join(expanded)
        };
        let canonical = canonicalize_allow_missing(&absolute)?;
        if self.allowed_roots.is_empty() {
            return Ok(canonical);
        }
        for root in &self.allowed_roots {
            let root_canon = canonicalize_allow_missing(root)?;
            if canonical.starts_with(&root_canon) {
                return Ok(canonical);
            }
        }
        Err(AppError::PathNotAllowed(absolute.display().to_string()))
    }
}

/// `canonicalize` для ещё не существующих файлов: каноникализируем
/// существующего родителя и присоединяем оставшиеся компоненты.
fn canonicalize_allow_missing(path: &Path) -> AppResult<PathBuf> {
    if let Ok(p) = std::fs::canonicalize(path) {
        return Ok(p);
    }
    let mut missing: Vec<std::ffi::OsString> = Vec::new();
    let mut current = path.to_path_buf();
    loop {
        match std::fs::canonicalize(&current) {
            Ok(base) => {
                let mut out = base;
                for part in missing.iter().rev() {
                    out.push(part);
                }
                return Ok(out);
            }
            Err(_) => {
                let name = current.file_name().map(|s| s.to_os_string());
                match name {
                    Some(name) => {
                        missing.push(name);
                        if !current.pop() {
                            return Ok(path.to_path_buf());
                        }
                    }
                    None => return Ok(path.to_path_buf()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy_with_root(root: &Path) -> Policy {
        Policy {
            enable_write: true,
            destructive_require_confirm: true,
            allowed_roots: vec![root.to_path_buf()],
            command_allowlist: vec!["appspec".into()],
            audit_writes: true,
        }
    }

    #[test]
    fn write_gate() {
        let p = Policy {
            enable_write: false,
            destructive_require_confirm: true,
            allowed_roots: vec![],
            command_allowlist: vec!["appspec".into()],
            audit_writes: true,
        };
        assert!(matches!(
            p.authorize(Gate::Write, true),
            Err(AppError::WriteDisabled)
        ));
        assert!(p.authorize(Gate::Read, false).is_ok());
    }

    #[test]
    fn confirm_gate() {
        let p = policy_with_root(Path::new("/tmp"));
        assert!(matches!(
            p.authorize(Gate::Destructive, false),
            Err(AppError::ConfirmRequired)
        ));
        assert!(p.authorize(Gate::Destructive, true).is_ok());
    }

    #[test]
    fn path_sandbox_rejects_parent_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let p = policy_with_root(dir.path());
        let inside = dir.path().join("a.appspec");
        assert!(p.resolve_path(&inside).is_ok());
        let outside = dir.path().join("..").join("escape.appspec");
        assert!(matches!(
            p.resolve_path(&outside),
            Err(AppError::PathNotAllowed(_))
        ));
    }

    #[test]
    fn command_allowlist() {
        let p = policy_with_root(Path::new("/tmp"));
        assert!(p.command_allowed("/usr/bin/appspec"));
        assert!(!p.command_allowed("/bin/sh"));
    }
}
