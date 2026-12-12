//! Примеры конфигурации должны быть валидным TOML и проходить валидацию.

use std::path::PathBuf;

use appspec_mcp::config::{Config, LoadOptions};

fn parse(path: PathBuf) {
    let cfg = Config::load(&LoadOptions {
        path: Some(path.clone()),
        ..Default::default()
    })
    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(cfg.schema, 1);
}

#[test]
fn crate_example_parses() {
    parse(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config.example.toml"));
}

#[test]
fn openspec_example_parses() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../openspec/changes/add-appspec-mcp/examples/config.example.toml");
    if path.is_file() {
        parse(path);
    }
}
