//! `appspec site init`: каркас сайта и первичные настройки (SC-1…SC-5).
//!
//! Создаёт `site.toml` с источником и интервалом обновления, шаблоны,
//! ассеты, словари, пустой каталог и `.nojekyll`. Повторный запуск не
//! перезаписывает `site.toml` без `--force`.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use toml::Value;

use super::assets;
use super::cli::InitArgs;
use super::config::{parse_interval, DEFAULT_IPNS_GATEWAY};

const BASE: &str = include_str!("../../templates/site/base.html.j2");
const MACROS: &str = include_str!("../../templates/site/macros.html.j2");
const INDEX: &str = include_str!("../../templates/site/index.html.j2");
const PACKAGE: &str = include_str!("../../templates/site/package.html.j2");
const LIST: &str = include_str!("../../templates/site/list.html.j2");
const NOT_FOUND: &str = include_str!("../../templates/site/404.html.j2");
const I18N_EN: &str = include_str!("../../i18n/en.toml");
const I18N_RU: &str = include_str!("../../i18n/ru.toml");

enum SourceSpec {
    Local(PathBuf),
    Http(String),
    Ipns { name: String, gateway: String },
    Ipfs { cid: String, gateway: String },
}

pub fn run(args: &InitArgs) -> Result<i32> {
    let out = args.out.clone().unwrap_or_else(|| PathBuf::from("site"));

    let source = match parse_source(args) {
        Ok(s) => s,
        Err(msg) => {
            eprintln!("site init: {msg}");
            return Ok(2);
        }
    };

    let refresh = args.refresh.trim();
    if parse_interval(refresh).is_err() {
        eprintln!("site init: invalid --refresh: {refresh}");
        return Ok(2);
    }

    let site_toml = out.join("site.toml");
    if site_toml.exists() && !args.force {
        eprintln!(
            "site init: {} already exists (use --force to overwrite)",
            site_toml.display()
        );
        return Ok(1);
    }

    std::fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
    for dir in ["templates/site", "assets", "i18n", "catalog"] {
        std::fs::create_dir_all(out.join(dir))?;
    }

    let languages = match &args.lang {
        Some(s) => s
            .split(',')
            .map(|x| x.trim().to_ascii_lowercase())
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>(),
        None => vec!["en".to_string(), "ru".to_string()],
    };
    if languages.is_empty() {
        eprintln!("site init: --lang must contain at least one language");
        return Ok(2);
    }

    let text = render_site_toml(&source, refresh, &languages);
    std::fs::write(&site_toml, text).with_context(|| format!("writing {}", site_toml.display()))?;

    assets::write_static(&out)?;

    for (name, body) in [
        ("base.html.j2", BASE),
        ("macros.html.j2", MACROS),
        ("index.html.j2", INDEX),
        ("package.html.j2", PACKAGE),
        ("list.html.j2", LIST),
        ("404.html.j2", NOT_FOUND),
    ] {
        write_if_missing(&out.join("templates/site").join(name), body.as_bytes())?;
    }
    write_if_missing(&out.join("i18n/en.toml"), I18N_EN.as_bytes())?;
    write_if_missing(&out.join("i18n/ru.toml"), I18N_RU.as_bytes())?;
    write_if_missing(&out.join(".nojekyll"), b"")?;

    let source_desc = match &source {
        SourceSpec::Local(p) => p.display().to_string(),
        SourceSpec::Http(u) => u.clone(),
        SourceSpec::Ipns { name, .. } => format!("ipns://{name}"),
        SourceSpec::Ipfs { cid, .. } => format!("ipfs://{cid}"),
    };

    if args.json {
        let report = serde_json::json!({
            "status": "ok",
            "out": out.display().to_string(),
            "source": source_desc,
            "refresh": refresh,
            "languages": languages,
        });
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "site: initialized {} (source: {source_desc}, refresh: {refresh})",
            out.display()
        );
    }
    Ok(0)
}

fn parse_source(args: &InitArgs) -> std::result::Result<SourceSpec, String> {
    let src = args.source.trim();
    if src.is_empty() {
        return Err("--source is empty".into());
    }
    let gateway = args
        .ipns_gateway
        .clone()
        .unwrap_or_else(|| DEFAULT_IPNS_GATEWAY.to_string());
    let list = super::config::parse_gateways(&gateway);
    if let Err(e) = super::config::validate_gateways(&list, "ipns_gateway") {
        return Err(e.to_string());
    }

    if let Some(name) = src.strip_prefix("ipns://") {
        let name = name.trim_end_matches('/');
        if name.is_empty() {
            return Err("ipns:// source has no name".into());
        }
        return Ok(SourceSpec::Ipns {
            name: name.to_string(),
            gateway: list.join(","),
        });
    }
    if let Some(cid) = src.strip_prefix("ipfs://") {
        let cid = cid.trim_end_matches('/');
        if cid.is_empty() {
            return Err("ipfs:// source has no CID".into());
        }
        return Ok(SourceSpec::Ipfs {
            cid: cid.to_string(),
            gateway: list.join(","),
        });
    }
    if src.starts_with("http://") || src.starts_with("https://") {
        return Ok(SourceSpec::Http(src.to_string()));
    }
    if src.contains("://") {
        return Err(format!(
            "unsupported source scheme: {src} (expected a path, http(s)://, ipns:// or ipfs://)"
        ));
    }
    let path = PathBuf::from(src);
    if !path.is_dir() {
        return Err(format!("repository directory not found: {src}"));
    }
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    Ok(SourceSpec::Local(path))
}

fn render_site_toml(source: &SourceSpec, refresh: &str, languages: &[String]) -> String {
    let mut root = toml::map::Map::new();
    root.insert("schema".into(), Value::Integer(1));

    let mut site = toml::map::Map::new();
    site.insert("title".into(), Value::String("Appspec Store".into()));
    site.insert("description".into(), Value::String(String::new()));
    site.insert("base_url".into(), Value::String(String::new()));
    site.insert(
        "languages".into(),
        Value::Array(languages.iter().cloned().map(Value::String).collect()),
    );
    site.insert("out".into(), Value::String("public".into()));
    site.insert("feeds".into(), Value::Boolean(true));
    root.insert("site".into(), Value::Table(site));

    let mut src = toml::map::Map::new();
    match source {
        SourceSpec::Local(p) => {
            src.insert("kind".into(), Value::String("local".into()));
            src.insert("root".into(), Value::String(p.display().to_string()));
        }
        SourceSpec::Http(u) => {
            src.insert("kind".into(), Value::String("http".into()));
            src.insert("url".into(), Value::String(u.clone()));
        }
        SourceSpec::Ipns { name, gateway } => {
            src.insert("kind".into(), Value::String("ipns".into()));
            src.insert("ipns".into(), Value::String(name.clone()));
            src.insert("ipns_gateway".into(), Value::String(gateway.clone()));
        }
        SourceSpec::Ipfs { cid, gateway } => {
            src.insert("kind".into(), Value::String("ipfs".into()));
            src.insert("ipfs".into(), Value::String(cid.clone()));
            src.insert("ipns_gateway".into(), Value::String(gateway.clone()));
        }
    }
    root.insert("source".into(), Value::Table(src));

    let mut runtime = toml::map::Map::new();
    runtime.insert("enabled".into(), Value::Boolean(true));
    runtime.insert("refresh".into(), Value::String(refresh.to_string()));
    runtime.insert("service_worker".into(), Value::Boolean(false));
    root.insert("runtime".into(), Value::Table(runtime));

    let mut catalog = toml::map::Map::new();
    catalog.insert("dir".into(), Value::String("catalog".into()));
    root.insert("catalog".into(), Value::Table(catalog));

    toml::to_string_pretty(&Value::Table(root)).unwrap_or_default()
}

fn write_if_missing(path: &Path, bytes: &[u8]) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}
