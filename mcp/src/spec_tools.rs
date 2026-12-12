//! Чтение, раскрытие макросов и валидация `.appspec` без побочных эффектов.
//!
//! Это не замена `appspec load_spec`, а read-only проверка для MCP. Полная
//! parity появится вместе с `appspec-core` (ADR-001).

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecKind {
    App,
    Bundle,
    Unknown,
    Ambiguous,
}

impl SpecKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Bundle => "bundle",
            Self::Unknown => "unknown",
            Self::Ambiguous => "ambiguous",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Validation {
    pub kind: SpecKind,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl Validation {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

pub fn parse_text(text: &str) -> AppResult<toml::Value> {
    toml::from_str(text).map_err(|e| AppError::BadRequest(format!("TOML parse error: {e}")))
}

pub fn parse_file(path: &Path) -> AppResult<toml::Value> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| AppError::BadRequest(format!("reading {}: {e}", path.display())))?;
    parse_text(&text)
}

pub fn kind_of(value: &toml::Value) -> SpecKind {
    let has_pkg = value.get("package").is_some();
    let has_bundle = value.get("bundle").is_some();
    match (has_pkg, has_bundle) {
        (true, false) => SpecKind::App,
        (false, true) => SpecKind::Bundle,
        (true, true) => SpecKind::Ambiguous,
        (false, false) => SpecKind::Unknown,
    }
}

/// Раскрыть RPM-style макросы так же, как `appspec load_spec`.
pub fn expand_macros(value: &mut toml::Value) -> AppResult<()> {
    let mut map = builtins(value);
    if let Some(user) = value.get("macros").and_then(|m| m.as_table()) {
        for (k, v) in user {
            if let Some(s) = v.as_str() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }

    // Секция `macros` сама не раскрывается.
    if let Some(root) = value.as_table_mut() {
        for (key, child) in root.iter_mut() {
            if key == "macros" {
                continue;
            }
            expand_node(child, &map);
        }
    }

    // Стабилизация: до 16 проходов, как в appspec.
    for _ in 0..16 {
        if !contains_macro(value) {
            return Ok(());
        }
        expand_user_pass(value, &map);
    }
    Err(AppError::BadRequest(
        "macro expansion did not stabilise after 16 passes (cycle?)".into(),
    ))
}

fn builtins(value: &toml::Value) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    if let Some(pkg) = value.get("package").and_then(|p| p.as_table()) {
        for key in ["name", "version", "bin"] {
            if let Some(v) = pkg.get(key).and_then(|v| v.as_str()) {
                m.insert(key.to_string(), v.to_string());
            }
        }
    }
    if let Some(bundle) = value.get("bundle").and_then(|b| b.as_table()) {
        for key in ["name", "version", "bin"] {
            if let Some(v) = bundle.get(key).and_then(|v| v.as_str()) {
                m.insert(key.to_string(), v.to_string());
            }
        }
    }
    let base = value
        .get("build")
        .and_then(|b| b.get("base"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let arch = value
        .get("build")
        .and_then(|b| b.get("arch"))
        .and_then(|v| v.as_str())
        .unwrap_or("amd64");

    m.insert("base".into(), base.to_string());
    m.insert("arch".into(), arch.to_string());
    m.insert("_prefix".into(), "/usr".into());
    m.insert("_bindir".into(), "/usr/bin".into());
    m.insert("_sbindir".into(), "/usr/sbin".into());
    m.insert("_libexecdir".into(), "/usr/libexec".into());
    m.insert("_datadir".into(), "/usr/share".into());
    m.insert("_sysconfdir".into(), "/etc".into());
    m.insert("_localstatedir".into(), "/var".into());
    m.insert("_rundir".into(), "/run".into());
    m.insert("_tmppath".into(), "/tmp".into());

    let lower = base.to_ascii_lowercase();
    let libdir = if lower.contains("alpine") {
        "/usr/lib".to_string()
    } else if lower.contains("debian") || lower.contains("ubuntu") {
        if arch == "arm64" || arch == "aarch64" {
            "/usr/lib/aarch64-linux-gnu".to_string()
        } else {
            "/usr/lib/x86_64-linux-gnu".to_string()
        }
    } else {
        "/usr/lib64".to_string()
    };
    m.insert("_libdir".into(), libdir);
    m
}

fn expand_node(node: &mut toml::Value, map: &BTreeMap<String, String>) {
    match node {
        toml::Value::String(s) => *s = expand_string(s, map),
        toml::Value::Array(a) => {
            for v in a {
                expand_node(v, map);
            }
        }
        toml::Value::Table(t) => {
            for (k, v) in t.iter_mut() {
                if k != "macros" {
                    expand_node(v, map);
                }
            }
        }
        _ => {}
    }
}

fn expand_user_pass(value: &mut toml::Value, map: &BTreeMap<String, String>) {
    if let Some(root) = value.as_table_mut() {
        for (key, child) in root.iter_mut() {
            if key == "macros" {
                continue;
            }
            expand_node(child, map);
        }
    }
}

fn expand_string(input: &str, map: &BTreeMap<String, String>) -> String {
    const SENTINEL: char = '\u{1}';
    // `%%` -> literal `%`
    let mut s = input.replace("%%", &SENTINEL.to_string());
    let mut out = String::with_capacity(s.len());
    let bytes: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '%' && i + 1 < bytes.len() && bytes[i + 1] == '{' {
            if let Some(end_rel) = bytes[i + 2..].iter().position(|c| *c == '}') {
                let end = i + 2 + end_rel;
                let expr: String = bytes[i + 2..end].iter().collect();
                out.push_str(&resolve_expr(&expr, map));
                i = end + 1;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    s = out.replace(SENTINEL, "%");
    s
}

fn resolve_expr(expr: &str, map: &BTreeMap<String, String>) -> String {
    if let Some(name) = expr.strip_prefix('?') {
        return map.get(name).cloned().unwrap_or_default();
    }
    if let Some((name, default)) = expr.split_once(':') {
        return map
            .get(name)
            .cloned()
            .unwrap_or_else(|| default.to_string());
    }
    map.get(expr)
        .cloned()
        .unwrap_or_else(|| format!("%{{{expr}}}"))
}

fn contains_macro(value: &toml::Value) -> bool {
    fn walk(v: &toml::Value) -> bool {
        match v {
            toml::Value::String(s) => s.contains("%{"),
            toml::Value::Array(a) => a.iter().any(walk),
            toml::Value::Table(t) => t.iter().any(|(k, v)| k != "macros" && walk(v)),
            _ => false,
        }
    }
    walk(value)
}

/// Проверки, повторяющие `Spec::validate()` и базовую структуру bundle.
pub fn validate(value: &toml::Value) -> Validation {
    let kind = kind_of(value);
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    match kind {
        SpecKind::Ambiguous => {
            errors.push("file contains both [package] and [bundle]".into());
        }
        SpecKind::Unknown => {
            errors.push("file contains neither [package] nor [bundle]".into());
        }
        SpecKind::App => validate_package(value, &mut errors),
        SpecKind::Bundle => validate_bundle(value, &mut errors, &mut warnings),
    }

    if let Some(build) = value.get("build") {
        if let Some(digest) = build.get("base_digest").and_then(|v| v.as_str()) {
            if let Err(e) = validate_digest(digest) {
                errors.push(e);
            }
        }
    }
    if let Some(deps) = value.get("dependencies") {
        validate_dependencies(deps, &mut errors);
    }

    Validation {
        kind,
        errors,
        warnings,
    }
}

fn validate_package(value: &toml::Value, errors: &mut Vec<String>) {
    let Some(pkg) = value.get("package").and_then(|p| p.as_table()) else {
        errors.push("[package] must be a table".into());
        return;
    };
    let name = pkg.get("name").and_then(|v| v.as_str()).unwrap_or("");
    if name.is_empty() {
        errors.push("[package].name is required".into());
    } else if let Err(e) = validate_package_name(name) {
        errors.push(e);
    }
    if pkg
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .is_empty()
    {
        errors.push("[package].version is required".into());
    }
}

fn validate_bundle(value: &toml::Value, errors: &mut Vec<String>, warnings: &mut Vec<String>) {
    let Some(bundle) = value.get("bundle").and_then(|b| b.as_table()) else {
        errors.push("[bundle] must be a table".into());
        return;
    };
    if bundle
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .is_empty()
    {
        errors.push("[bundle].name is required".into());
    }

    let mut names: Vec<String> = Vec::new();
    if let Some(components) = value.get("components").and_then(|c| c.as_array()) {
        for (idx, comp) in components.iter().enumerate() {
            let Some(t) = comp.as_table() else {
                errors.push(format!("components[{idx}] must be a table"));
                continue;
            };
            let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.is_empty() {
                errors.push(format!("components[{idx}].name is required"));
            } else if names.contains(&name.to_string()) {
                errors.push(format!("duplicate component name: {name}"));
            } else {
                names.push(name.to_string());
            }
            let sources = ["spec", "sif", "cid", "manifest", "repo"]
                .iter()
                .filter(|k| t.get(**k).is_some())
                .count();
            if sources != 1 {
                errors.push(format!(
                    "components[{idx}] must have exactly one of spec|sif|cid|manifest|repo"
                ));
            }
            if t.get("repo").is_some() {
                warnings.push(format!("components[{idx}].repo is deprecated; use spec = "));
            }
        }
    }

    let mut ext_names: Vec<String> = Vec::new();
    if let Some(extensions) = value.get("extensions").and_then(|e| e.as_array()) {
        for (idx, ext) in extensions.iter().enumerate() {
            let Some(t) = ext.as_table() else {
                errors.push(format!("extensions[{idx}] must be a table"));
                continue;
            };
            let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.is_empty() {
                errors.push(format!("extensions[{idx}].name is required"));
            } else if ext_names.contains(&name.to_string()) {
                errors.push(format!("duplicate extension name: {name}"));
            } else {
                ext_names.push(name.to_string());
            }
            let sources = ["file", "cid", "url"]
                .iter()
                .filter(|k| t.get(**k).is_some())
                .count();
            if sources > 1 {
                errors.push(format!(
                    "extensions[{idx}] must have at most one of file|cid|url"
                ));
            }
        }
    }
}

fn validate_package_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return Err(format!("invalid package name: {name}")),
    }
    if name
        .chars()
        .any(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')))
    {
        return Err(format!("invalid package name: {name}"));
    }
    Ok(())
}

fn validate_digest(digest: &str) -> Result<(), String> {
    let Some(hex) = digest.strip_prefix("sha256:") else {
        return Err(format!("base_digest must start with sha256:, got {digest}"));
    };
    if hex.len() != 64
        || !hex
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return Err(format!(
            "base_digest must be sha256:<64 lowercase hex>, got {digest}"
        ));
    }
    Ok(())
}

fn validate_dependencies(deps: &toml::Value, errors: &mut Vec<String>) {
    if let Some(requires) = deps.get("requires").and_then(|v| v.as_array()) {
        for r in requires {
            let s = r.as_str().unwrap_or("");
            if s.contains(',') {
                errors.push(format!("requires entry must not contain ',': {s}"));
                continue;
            }
            let mut parts = s.split_whitespace();
            let name = parts.next().unwrap_or("");
            if name.is_empty() {
                errors.push("requires entry has empty name".into());
                continue;
            }
            let rest: Vec<&str> = parts.collect();
            if rest.len() == 1 {
                // `name >=1.0` — оператор и версия вместе.
                validate_version_op(rest[0], s, errors);
            } else if rest.len() == 2 {
                validate_version_op(rest[0], s, errors);
                if rest[1].is_empty() {
                    errors.push(format!("requires entry has empty version: {s}"));
                }
            } else if rest.len() > 2 {
                errors.push(format!("invalid requires entry: {s}"));
            }
        }
    }
    for key in ["provides", "conflicts", "replaces"] {
        if let Some(items) = deps.get(key).and_then(|v| v.as_array()) {
            for item in items {
                let s = item.as_str().unwrap_or("");
                if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c == ',') {
                    errors.push(format!("{key} entry must be a bare name: {s}"));
                }
            }
        }
    }
}

fn validate_version_op(token: &str, entry: &str, errors: &mut Vec<String>) {
    let op = token
        .chars()
        .take_while(|c| matches!(c, '>' | '<' | '='))
        .collect::<String>();
    if op.is_empty() || !matches!(op.as_str(), "=" | ">" | "<" | ">=" | "<=") {
        errors.push(format!(
            "invalid version operator in requires entry: {entry}"
        ));
    }
}

/// Временный каталог без внешних зависимостей.
pub struct TempDir {
    pub path: std::path::PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> AppResult<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "appspec-mcp-{prefix}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> toml::Value {
        toml::from_str(s).unwrap()
    }

    #[test]
    fn package_kind_and_name() {
        let v = parse("[package]\nname = \"demo\"\nversion = \"1.0\"\n");
        let r = validate(&v);
        assert_eq!(r.kind, SpecKind::App);
        assert!(r.is_valid(), "{:?}", r.errors);
    }

    #[test]
    fn macros_expand() {
        let mut v = parse(
            "[package]\nname = \"demo\"\nversion = \"1.2\"\n\
             [build]\nbase = \"debian:trixie\"\n\
             [x]\npath = \"%{_bindir}/%{name}\"\nopt = \"%{?nope}\"\ndef = \"%{nope:fallback}\"\n",
        );
        expand_macros(&mut v).unwrap();
        assert_eq!(v["x"]["path"].as_str(), Some("/usr/bin/demo"));
        assert_eq!(v["x"]["opt"].as_str(), Some(""));
        assert_eq!(v["x"]["def"].as_str(), Some("fallback"));
    }

    #[test]
    fn digest_is_validated() {
        let v = parse(
            "[package]\nname = \"demo\"\nversion = \"1\"\n[build]\nbase_digest = \"sha256:xyz\"\n",
        );
        let r = validate(&v);
        assert!(!r.is_valid());
        assert!(r.errors.iter().any(|e| e.contains("base_digest")));
    }

    #[test]
    fn both_sections_are_rejected() {
        let v = parse("[package]\nname=\"a\"\nversion=\"1\"\n[bundle]\nname=\"b\"\n");
        let r = validate(&v);
        assert_eq!(r.kind, SpecKind::Ambiguous);
        assert!(!r.is_valid());
    }

    #[test]
    fn bundle_component_source_is_required() {
        let v = parse("[bundle]\nname=\"b\"\n[[components]]\nname=\"c\"\n");
        let r = validate(&v);
        assert!(r.errors.iter().any(|e| e.contains("exactly one of")));
    }
}
