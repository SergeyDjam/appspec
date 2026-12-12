//! Реестр скиллов: `SKILL.md` (OpenCode-совместимый frontmatter) +
//! опциональный `skill.toml`.
//!
//! v1: prompt-скиллы. Workflow-скиллы появятся при
//! `[skills].allow_workflow_skills = true` (T7).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Skills as SkillsConfig;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillKind {
    Prompt,
    Workflow,
}

impl SkillKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::Workflow => "workflow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub tool: String,
    #[serde(default = "empty_toml")]
    pub args: toml::Value,
    #[serde(default)]
    pub continue_on_error: bool,
}

fn empty_toml() -> toml::Value {
    toml::Value::Table(toml::value::Table::new())
}

#[derive(Debug, Clone, Serialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kind: SkillKind,
    pub allowed_tools: Vec<String>,
    pub confirm_tools: Vec<String>,
    pub requires_confirm: bool,
    pub ollama_role: Option<String>,
    pub inputs: Option<toml::Value>,
    pub steps: Vec<WorkflowStep>,
    pub max_steps: usize,
    pub path: PathBuf,
    pub body: String,
}

#[derive(Debug, Clone, Default)]
pub struct SkillRegistry {
    pub skills: Vec<Skill>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SkillToml {
    schema: Option<u32>,
    id: Option<String>,
    version: Option<String>,
    kind: Option<String>,
    allowed_tools: Vec<String>,
    confirm_tools: Vec<String>,
    inputs: Option<toml::Value>,
    requires_ollama_role: Option<String>,
    #[serde(default)]
    steps: Vec<WorkflowStep>,
    #[serde(default)]
    max_steps: Option<usize>,
}

impl SkillRegistry {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn load(cfg: &SkillsConfig) -> AppResult<Self> {
        if !cfg.enabled {
            return Ok(Self::empty());
        }
        let mut skills = Vec::new();
        for dir in &cfg.dirs {
            if !dir.is_dir() {
                continue;
            }
            let dir_canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone());
            let entries = std::fs::read_dir(dir)
                .map_err(|e| AppError::SkillInvalid(format!("{}: {e}", dir.display())))?;
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let file = path.join("SKILL.md");
                if !file.is_file() {
                    continue;
                }
                let skill_canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                if !skill_canon.starts_with(&dir_canon) {
                    return Err(AppError::SkillInvalid(format!(
                        "skill {} escapes {}",
                        path.display(),
                        dir.display()
                    )));
                }
                let meta = std::fs::metadata(&file)
                    .map_err(|e| AppError::SkillInvalid(format!("{}: {e}", file.display())))?;
                if meta.len() as usize > cfg.max_skill_bytes {
                    return Err(AppError::SkillInvalid(format!(
                        "{} is {} bytes (max_skill_bytes = {})",
                        file.display(),
                        meta.len(),
                        cfg.max_skill_bytes
                    )));
                }
                let text = std::fs::read_to_string(&file)
                    .map_err(|e| AppError::SkillInvalid(format!("{}: {e}", file.display())))?;
                let id = entry.file_name().to_string_lossy().to_string();
                let skill = parse_skill(&id, &path, &text, cfg)?;
                if let Some(existing) = skills.iter().find(|s: &&Skill| s.id == skill.id) {
                    return Err(AppError::SkillInvalid(format!(
                        "duplicate skill id '{}': {} and {}",
                        skill.id,
                        existing.path.display(),
                        skill.path.display()
                    )));
                }
                skills.push(skill);
            }
        }
        skills.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(Self { skills })
    }

    pub fn list(&self) -> &[Skill] {
        &self.skills
    }

    pub fn get(&self, id: &str) -> AppResult<&Skill> {
        self.skills
            .iter()
            .find(|s| s.id == id || s.name == id)
            .ok_or_else(|| AppError::SkillNotFound(id.to_string()))
    }
}

fn parse_skill(id: &str, dir: &Path, text: &str, cfg: &SkillsConfig) -> AppResult<Skill> {
    let (fm, body) = parse_frontmatter(text)?;
    let mut allowed_tools = parse_list(fm.get("allowed-tools"));
    let mut confirm_tools = parse_list(fm.get("confirm-tools"));
    let mut kind = match fm.get("kind").map(String::as_str) {
        Some("workflow") => SkillKind::Workflow,
        _ => SkillKind::Prompt,
    };
    if kind == SkillKind::Workflow && !cfg.allow_workflow_skills {
        return Err(AppError::SkillInvalid(format!(
            "skill '{id}' is a workflow but skills.allow_workflow_skills = false"
        )));
    }
    let mut inputs: Option<toml::Value> = None;
    let mut ollama_role = fm.get("ollama-role").cloned().filter(|s| !s.is_empty());
    let mut steps: Vec<WorkflowStep> = Vec::new();
    let mut max_steps = 20usize;

    let toml_path = dir.join("skill.toml");
    if toml_path.is_file() {
        let text = std::fs::read_to_string(&toml_path)
            .map_err(|e| AppError::SkillInvalid(format!("{}: {e}", toml_path.display())))?;
        let extra: SkillToml = toml::from_str(&text)
            .map_err(|e| AppError::SkillInvalid(format!("{}: {e}", toml_path.display())))?;
        if !extra.allowed_tools.is_empty() {
            allowed_tools = extra.allowed_tools;
        }
        if !extra.confirm_tools.is_empty() {
            confirm_tools = extra.confirm_tools;
        }
        if let Some(k) = extra.kind.as_deref() {
            kind = match k {
                "workflow" => SkillKind::Workflow,
                "prompt" => SkillKind::Prompt,
                other => {
                    return Err(AppError::SkillInvalid(format!(
                        "{}: unknown kind '{other}'",
                        toml_path.display()
                    )))
                }
            };
            if kind == SkillKind::Workflow && !cfg.allow_workflow_skills {
                return Err(AppError::SkillInvalid(format!(
                    "skill '{id}' is a workflow but skills.allow_workflow_skills = false"
                )));
            }
        }
        if extra.inputs.is_some() {
            inputs = extra.inputs;
        }
        if extra.requires_ollama_role.is_some() {
            ollama_role = extra.requires_ollama_role;
        }
        if !extra.steps.is_empty() {
            steps = extra.steps;
        }
        if let Some(m) = extra.max_steps {
            max_steps = m;
        }
    }

    if kind == SkillKind::Workflow && steps.is_empty() {
        return Err(AppError::SkillInvalid(format!(
            "workflow skill '{id}' has no [[steps]] in skill.toml"
        )));
    }

    let name = fm
        .get("name")
        .cloned()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::SkillInvalid(format!("{}/SKILL.md: name is required", dir.display()))
        })?;
    let description = fm.get("description").cloned().unwrap_or_default();

    Ok(Skill {
        id: id.to_string(),
        name,
        description,
        kind,
        allowed_tools,
        confirm_tools,
        requires_confirm: fm
            .get("requires-confirm")
            .map(|v| v == "true")
            .unwrap_or(false),
        ollama_role,
        inputs,
        steps,
        max_steps,
        path: dir.join("SKILL.md"),
        body: body.trim().to_string(),
    })
}

/// Минимальный YAML-frontmatter: `key: value`, `key: >-` + отступы,
/// inline-списки `[a, b]`. Полный YAML не поддерживается намеренно.
fn parse_frontmatter(text: &str) -> AppResult<(BTreeMap<String, String>, String)> {
    let text = text.trim_start_matches('\u{feff}');
    if !text.starts_with("---") {
        return Err(AppError::SkillInvalid(
            "SKILL.md must start with YAML frontmatter (`---`)".into(),
        ));
    }
    let rest = &text[3..];
    let end = rest
        .find("\n---")
        .ok_or_else(|| AppError::SkillInvalid("unterminated frontmatter".into()))?;
    let fm = &rest[..end];
    let body = rest[end + 4..].trim_start_matches(['\r', '\n']).to_string();

    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in fm.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(key) = &current {
                let entry = map.entry(key.clone()).or_default();
                if !entry.is_empty() {
                    entry.push(' ');
                }
                entry.push_str(line.trim());
            }
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().to_string();
        let value = v.trim();
        if matches!(value, ">-" | ">" | "|" | "|-") {
            map.insert(key.clone(), String::new());
        } else {
            map.insert(key.clone(), unquote(value));
        }
        current = Some(key);
    }
    Ok((map, body))
}

fn unquote(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        return v[1..v.len() - 1].to_string();
    }
    v.to_string()
}

fn parse_list(value: Option<&String>) -> Vec<String> {
    let Some(value) = value else {
        return Vec::new();
    };
    let v = value.trim();
    let v = v.trim_start_matches('[').trim_end_matches(']');
    v.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_and_list() {
        let text = "---\nname: demo\ndescription: >-\n  multi line\n  text\nallowed-tools: [spec_*, build_plan]\n---\n# body\n";
        let (fm, body) = parse_frontmatter(text).unwrap();
        assert_eq!(fm.get("name").unwrap(), "demo");
        assert!(fm.get("description").unwrap().contains("multi line text"));
        assert_eq!(
            parse_list(fm.get("allowed-tools")),
            vec!["spec_*", "build_plan"]
        );
        assert!(body.contains("# body"));
    }

    #[test]
    fn missing_frontmatter_is_rejected() {
        assert!(parse_frontmatter("# no frontmatter").is_err());
    }
}
