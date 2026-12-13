//! Машиночитаемый и человекочитаемый отчёт сборки.

use serde::Serialize;

use super::model::CatalogModel;

#[derive(Debug, Serialize)]
pub struct Report {
    pub status: &'static str,
    pub generator: String,
    pub source: String,
    pub out: String,
    pub packages: usize,
    pub versions: usize,
    pub skipped: usize,
    pub pages: usize,
    pub warnings: Vec<String>,
    pub drift: Vec<String>,
}

impl Report {
    pub fn new(
        model: &CatalogModel,
        source: &str,
        out: &str,
        drift: Vec<String>,
        pages: usize,
    ) -> Self {
        Self {
            status: if drift.is_empty() { "ok" } else { "drift" },
            generator: model.generator.clone(),
            source: source.to_string(),
            out: out.to_string(),
            packages: model.packages.len(),
            versions: model.packages.iter().map(|p| p.versions.len()).sum(),
            skipped: model.skipped,
            pages,
            warnings: model.warnings.clone(),
            drift,
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn print_human(&self) {
        eprintln!(
            "site: {} (packages={}, versions={}, pages={}, warnings={})",
            self.status,
            self.packages,
            self.versions,
            self.pages,
            self.warnings.len()
        );
        for w in &self.warnings {
            eprintln!("warning: {w}");
        }
        for d in &self.drift {
            eprintln!("drift: {d}");
        }
    }
}
