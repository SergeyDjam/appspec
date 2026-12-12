//! `LibBackend` — typed read-only spec API from the `appspec` library.
//!
//! Enabled with `[appspec].backend = "lib"`. Only `spec_parse`/`spec_validate`
//! for `[package]` specs use this path; everything else still goes through the
//! CLI adapter, so write semantics stay identical.

use std::path::Path;

use crate::error::{AppError, AppResult};

pub fn parse_text(text: &str) -> AppResult<serde_json::Value> {
    let spec =
        appspec::parse_spec_text(text).map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    serde_json::to_value(&spec).map_err(AppError::Json)
}

pub fn validate_text(text: &str) -> AppResult<serde_json::Value> {
    let spec =
        appspec::load_spec_from_text(text).map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    serde_json::to_value(&spec).map_err(AppError::Json)
}

pub fn parse_file(path: &Path) -> AppResult<serde_json::Value> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| AppError::BadRequest(format!("reading {}: {e}", path.display())))?;
    parse_text(&text)
}

pub fn validate_file(path: &Path) -> AppResult<serde_json::Value> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| AppError::BadRequest(format!("reading {}: {e}", path.display())))?;
    validate_text(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_expands_macros() {
        let v = parse_text(
            "[package]\nname=\"demo\"\nversion=\"1\"\n[runtime]\nsetup=\"x %{_bindir}/%{name}\"\n",
        )
        .unwrap();
        assert_eq!(v["package"]["name"], "demo");
        assert!(v["runtime"]["setup"]
            .as_str()
            .unwrap()
            .contains("/usr/bin/demo"));
    }

    #[test]
    fn validate_includes_inner_error_context() {
        let err = validate_text(
            "[package]\nname=\"demo\"\nversion=\"1\"\n[build]\nbase_digest=\"sha256:xyz\"\n",
        )
        .unwrap_err();
        assert!(err.to_string().contains("base_digest"), "{err}");
    }
}
