//! Загрузка `site.toml` и наложение CLI-флагов.
//!
//! Приоритет: CLI → site.toml → defaults. Конфиг не живёт внутри repo root
//! (аналогия с `repo-server.toml` в appspec).

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

use super::cli::BuildArgs;

pub const DEFAULT_REFRESH: &str = "60m";
pub const DEFAULT_IPNS_GATEWAY: &str = "https://ipfs.io";

#[derive(Debug, Clone)]
pub struct Config {
    pub title: String,
    pub description: String,
    pub base_url: String,
    pub languages: Vec<String>,
    pub out: PathBuf,
    pub page_size: usize,
    pub search: bool,
    pub feeds: bool,
    pub theme: String,
    pub strict: bool,
    pub clean: bool,
    pub check: bool,
    pub index_only: bool,
    pub jobs: usize,
    pub json: bool,

    pub runtime_enabled: bool,
    pub runtime_refresh_secs: u64,
    pub runtime_kind: String,
    /// Базовый URL источника для браузера; `None` — локальный режим
    /// (`data/catalog.json`).
    pub runtime_source: Option<String>,
    pub runtime_sources: Vec<String>,
    /// HTTPS-шаблон прокси для HTTP-источников в браузере (`{url}`).
    pub runtime_proxy: Option<String>,
    pub service_worker: bool,
    pub runtime_cache: String,

    pub icons_thesvg: bool,
    pub thesvg_ref: String,
    pub thesvg_base: String,
    pub icons_cache: PathBuf,

    pub source: SourceConfig,
    pub catalog_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct SourceConfig {
    pub root: Option<PathBuf>,
    pub url: Option<String>,
    pub profile: Option<String>,
    pub trusted_keys: Vec<PathBuf>,
    pub allow_unsigned: bool,
    /// `local` | `http` | `ipns` | `ipfs`.
    pub kind: String,
    pub ipns: Option<String>,
    pub ipfs: Option<String>,
    /// Упорядоченный список gateway'ей через запятую; первый — приоритетный
    /// (локальный gateway просто ставится первым).
    pub ipns_gateway: Option<String>,
}

pub(crate) fn parse_gateways(raw: &str) -> Vec<String> {
    raw.split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .collect()
}

pub(crate) fn validate_gateways(gateways: &[String], ctx: &str) -> Result<()> {
    for g in gateways {
        if !g.starts_with("http://") && !g.starts_with("https://") {
            bail!("{ctx}: gateway URL must start with http:// or https://, got `{g}`");
        }
    }
    Ok(())
}

/// Разобрать gateway-подобный HTTP-URL (`https://gw/ipns/<name>` или
/// `https://gw/ipfs/<cid>`) на `(kind, id)`.
pub(crate) fn gateway_url_target(url: &str) -> Option<(&'static str, String)> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let (_authority, path) = rest.split_once('/')?;
    let path = path.trim_matches('/');
    let mut parts = path.split('/');
    let kind = parts.next()?;
    let id = parts.next()?;
    if parts.next().is_some() || id.is_empty() {
        return None;
    }
    match kind {
        "ipns" => Some(("ipns", id.to_string())),
        "ipfs" => Some(("ipfs", id.to_string())),
        _ => None,
    }
}

/// Базовые URL для HTTP-источника. Если исходный URL — это gateway-ссылка
/// вида `<gateway>/ipns/<name>` или `<gateway>/ipfs/<cid>`, к ней добавляются
/// остальные gateway'и из упорядоченного списка как fallback (исходный URL
/// остаётся первым).
pub(crate) fn http_source_bases(url: &str, gateway_csv: &str) -> Vec<String> {
    let primary = url.trim_end_matches('/').to_string();
    let mut out = vec![primary.clone()];
    if let Some((kind, id)) = gateway_url_target(url) {
        for gateway in parse_gateways(gateway_csv) {
            let base = format!("{gateway}/{kind}/{id}");
            if !out.contains(&base) {
                out.push(base);
            }
        }
    }
    out
}

/// Нормализовать упорядоченный список gateway'ей: сохранить порядок
/// (первый — приоритетный), убрать дубли.
pub(crate) fn normalize_gateways(raw: &str, ctx: &str) -> Result<Vec<String>> {
    let list = parse_gateways(raw);
    validate_gateways(&list, ctx)?;
    let mut out = Vec::new();
    for g in list {
        if !out.contains(&g) {
            out.push(g);
        }
    }
    Ok(out)
}

#[derive(Deserialize, Default)]
struct RawConfig {
    #[serde(default)]
    site: RawSite,
    #[serde(default)]
    source: RawSource,
    #[serde(default)]
    runtime: RawRuntime,
    #[serde(default)]
    icons: RawIcons,
    #[serde(default)]
    catalog: RawCatalog,
}

#[derive(Deserialize)]
struct RawSite {
    #[serde(default = "default_title")]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    base_url: String,
    #[serde(default = "default_languages")]
    languages: Vec<String>,
    #[serde(default = "default_out")]
    out: PathBuf,
    #[serde(default = "default_page_size")]
    page_size: usize,
    #[serde(default)]
    search: bool,
    #[serde(default)]
    feeds: Option<bool>,
    #[serde(default = "default_theme")]
    theme: String,
}

#[derive(Deserialize, Default)]
struct RawSource {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    root: Option<PathBuf>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    ipns: Option<String>,
    #[serde(default)]
    ipfs: Option<String>,
    /// Упорядоченный список IPFS/IPNS gateway'ей через запятую (первый —
    /// приоритетный; локальный gateway просто ставится первым).
    #[serde(default, alias = "gateway", alias = "gateways", alias = "ipfs_gateway")]
    ipns_gateway: Option<String>,
    #[serde(default)]
    profile: Option<String>,
    #[serde(default)]
    trusted_keys: Vec<PathBuf>,
    #[serde(default)]
    allow_unsigned: bool,
}

#[derive(Deserialize, Default)]
struct RawRuntime {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    refresh: Option<String>,
    #[serde(default)]
    service_worker: Option<bool>,
    #[serde(default)]
    cache: Option<String>,
    #[serde(default)]
    proxy: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawCatalog {
    #[serde(default)]
    dir: Option<PathBuf>,
}

#[derive(Deserialize, Default)]
struct RawIcons {
    #[serde(default)]
    thesvg: Option<bool>,
    #[serde(default)]
    r#ref: Option<String>,
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    cache: Option<PathBuf>,
}

impl Default for RawSite {
    fn default() -> Self {
        Self {
            title: default_title(),
            description: String::new(),
            base_url: String::new(),
            languages: default_languages(),
            out: default_out(),
            page_size: default_page_size(),
            search: false,
            feeds: None,
            theme: default_theme(),
        }
    }
}

fn default_title() -> String {
    "Appspec Store".to_string()
}
fn default_languages() -> Vec<String> {
    vec!["en".to_string(), "ru".to_string()]
}
fn default_out() -> PathBuf {
    PathBuf::from("public")
}
fn default_page_size() -> usize {
    48
}
fn default_theme() -> String {
    "default".to_string()
}

fn default_cache() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into())).join(".cache")
        });
    base.join("appspec-site")
}

impl Config {
    pub fn load(args: &BuildArgs) -> Result<Self> {
        let raw: RawConfig = match &args.config {
            Some(p) => {
                if !p.is_file() {
                    bail!("--config not found: {}", p.display());
                }
                let text = std::fs::read_to_string(p)
                    .with_context(|| format!("reading {}", p.display()))?;
                toml::from_str(&text).with_context(|| format!("parsing {}", p.display()))?
            }
            None => {
                let p = Path::new("site.toml");
                if p.is_file() {
                    let text = std::fs::read_to_string(p)?;
                    toml::from_str(&text).with_context(|| format!("parsing {}", p.display()))?
                } else {
                    RawConfig::default()
                }
            }
        };

        let languages = match &args.lang {
            Some(s) => parse_languages(s)?,
            None => raw.site.languages.clone(),
        };
        if languages.is_empty() {
            bail!("at least one language is required");
        }

        let gateway_raw = args
            .ipns_gateway
            .clone()
            .or_else(|| raw.source.ipns_gateway.clone())
            .unwrap_or_else(|| DEFAULT_IPNS_GATEWAY.to_string());
        let merged = normalize_gateways(&gateway_raw, "IPFS/IPNS gateway")?;
        if merged.is_empty() {
            bail!("no IPFS/IPNS gateways configured");
        }
        let gateway = merged.join(",");

        let mut root = args.root.clone().or_else(|| raw.source.root.clone());
        let mut url = args.from.clone().or_else(|| raw.source.url.clone());
        let mut ipns = raw.source.ipns.clone();
        let mut ipfs = raw.source.ipfs.clone();
        let mut kind = raw.source.kind.clone();

        if let Some(src) = &args.source {
            if let Some(name) = src.strip_prefix("ipns://") {
                ipns = Some(name.trim_end_matches('/').to_string());
                ipfs = None;
                kind = Some("ipns".into());
                root = None;
                url = None;
            } else if let Some(cid) = src.strip_prefix("ipfs://") {
                ipfs = Some(cid.trim_end_matches('/').to_string());
                ipns = None;
                kind = Some("ipfs".into());
                root = None;
                url = None;
            } else if src.starts_with("http://") || src.starts_with("https://") {
                url = Some(src.clone());
                kind = Some("http".into());
                ipns = None;
                ipfs = None;
            } else if src.contains("://") {
                bail!("unsupported --source scheme: {src}");
            } else {
                root = Some(PathBuf::from(src));
                kind = Some("local".into());
                url = None;
                ipns = None;
                ipfs = None;
            }
        }

        if let Some(u) = url.clone() {
            if let Some(name) = u.strip_prefix("ipns://") {
                ipns = Some(name.trim_end_matches('/').to_string());
                ipfs = None;
                url = None;
                kind = Some("ipns".into());
            } else if let Some(cid) = u.strip_prefix("ipfs://") {
                ipfs = Some(cid.trim_end_matches('/').to_string());
                ipns = None;
                url = None;
                kind = Some("ipfs".into());
            }
        }

        let kind = kind.unwrap_or_else(|| {
            if ipns.is_some() {
                "ipns".to_string()
            } else if ipfs.is_some() {
                "ipfs".to_string()
            } else if url.is_some() {
                "http".to_string()
            } else {
                "local".to_string()
            }
        });

        match kind.as_str() {
            "ipns" => {
                let Some(name) = ipns.clone().filter(|n| !n.trim().is_empty()) else {
                    bail!(
                        "[source].kind = \"ipns\" requires [source].ipns or --source ipns://<name>"
                    );
                };
                let first = merged
                    .first()
                    .ok_or_else(|| anyhow!("no IPFS/IPNS gateways configured"))?;
                url = Some(format!("{first}/ipns/{name}"));
            }
            "ipfs" => {
                let Some(cid) = ipfs.clone().filter(|c| !c.trim().is_empty()) else {
                    bail!(
                        "[source].kind = \"ipfs\" requires [source].ipfs or --source ipfs://<cid>"
                    );
                };
                let first = merged
                    .first()
                    .ok_or_else(|| anyhow!("no IPFS/IPNS gateways configured"))?;
                url = Some(format!("{first}/ipfs/{cid}"));
            }
            "http" => {
                if url.is_none() {
                    bail!("[source].kind = \"http\" requires [source].url or --source <http URL>");
                }
            }
            "local" => {
                if url.is_some() || ipns.is_some() || ipfs.is_some() {
                    bail!("local source cannot be combined with url/ipns/ipfs");
                }
            }
            other => bail!("unknown [source].kind: {other} (expected local|http|ipns|ipfs)"),
        }

        if root.is_some() && url.is_some() {
            bail!("source root and url are mutually exclusive");
        }

        let runtime_enabled = if args.no_runtime {
            false
        } else if args.runtime {
            true
        } else {
            raw.runtime.enabled.unwrap_or(true)
        };
        let refresh_str = args
            .refresh
            .clone()
            .or_else(|| raw.runtime.refresh.clone())
            .unwrap_or_else(|| DEFAULT_REFRESH.to_string());
        let runtime_refresh_secs = parse_interval(&refresh_str)?;
        let base_url = args.base_url.clone().unwrap_or(raw.site.base_url.clone());
        let mut runtime_sources: Vec<String> = if !runtime_enabled {
            Vec::new()
        } else if kind == "ipns" || kind == "ipfs" {
            let id = if kind == "ipns" {
                ipns.as_deref().unwrap_or("")
            } else {
                ipfs.as_deref().unwrap_or("")
            };
            parse_gateways(&gateway)
                .into_iter()
                .map(|base| format!("{base}/{kind}/{id}"))
                .collect()
        } else if kind == "http" {
            url.as_deref()
                .map(|u| http_source_bases(u, &gateway))
                .unwrap_or_default()
        } else {
            url.clone().into_iter().collect()
        };
        let secure_page = base_url
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("https://");
        let runtime_proxy = args
            .runtime_proxy
            .clone()
            .or_else(|| raw.runtime.proxy.clone())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .and_then(|p| {
                if !secure_page || p.starts_with("https://") {
                    Some(p)
                } else {
                    eprintln!(
                        "warning: ignoring non-HTTPS runtime proxy {p}; \
                         an HTTPS page cannot use an HTTP proxy"
                    );
                    None
                }
            });
        // A page served over HTTPS cannot fetch plain HTTP in the browser
        // (mixed content). Keep HTTP gateways for the build-time HTTP client
        // and expose only HTTPS sources to the runtime/CSP unless an HTTPS
        // proxy is configured for them.
        if secure_page && runtime_proxy.is_none() {
            let before = runtime_sources.len();
            runtime_sources.retain(|s| s.starts_with("https://"));
            if runtime_sources.len() != before {
                eprintln!(
                    "warning: dropped {} plain-HTTP runtime source(s) for an HTTPS site; \
                     add an HTTPS IPNS gateway or set [runtime] proxy for live updates",
                    before - runtime_sources.len()
                );
            }
        }
        let runtime_source = runtime_sources.first().cloned();

        let source = SourceConfig {
            root,
            url,
            profile: args.profile.clone().or_else(|| raw.source.profile.clone()),
            trusted_keys: if args.trusted_keys.is_empty() {
                raw.source.trusted_keys.clone()
            } else {
                args.trusted_keys.clone()
            },
            allow_unsigned: args.allow_unsigned || raw.source.allow_unsigned,
            kind,
            ipns,
            ipfs,
            ipns_gateway: Some(gateway),
        };

        Ok(Config {
            title: raw.site.title,
            description: raw.site.description,
            base_url,
            languages,
            out: args.out.clone().unwrap_or(raw.site.out),
            page_size: args.page_size.unwrap_or(raw.site.page_size),
            search: args.search || raw.site.search,
            feeds: if args.no_feeds {
                false
            } else {
                raw.site.feeds.unwrap_or(true)
            },
            theme: raw.site.theme,
            strict: args.strict,
            clean: args.clean,
            check: args.check,
            index_only: args.index_only,
            jobs: args.jobs.unwrap_or(1).max(1),
            json: args.json,
            runtime_enabled,
            runtime_refresh_secs,
            runtime_kind: source_kind_for_runtime(&source),
            runtime_source,
            runtime_sources,
            runtime_proxy,
            service_worker: raw.runtime.service_worker.unwrap_or(false),
            runtime_cache: raw
                .runtime
                .cache
                .clone()
                .unwrap_or_else(|| "localStorage".to_string()),
            icons_thesvg: args.thesvg || raw.icons.thesvg.unwrap_or(false),
            thesvg_ref: args
                .thesvg_ref
                .clone()
                .or_else(|| raw.icons.r#ref.clone())
                .unwrap_or_else(|| super::thesvg::DEFAULT_REF.to_string()),
            thesvg_base: args
                .thesvg_base
                .clone()
                .or_else(|| raw.icons.base.clone())
                .unwrap_or_else(|| super::thesvg::DEFAULT_BASE.to_string()),
            icons_cache: args
                .thesvg_cache
                .clone()
                .or_else(|| raw.icons.cache.clone())
                .unwrap_or_else(default_cache),
            source,
            catalog_dir: args.catalog.clone().or_else(|| raw.catalog.dir.clone()),
        })
    }
}

fn source_kind_for_runtime(source: &SourceConfig) -> String {
    if source.ipns.is_some() {
        "ipns".to_string()
    } else if source.ipfs.is_some() {
        "ipfs".to_string()
    } else if source.url.is_some() {
        "http".to_string()
    } else {
        "local".to_string()
    }
}

/// `60m`, `1h`, `30s` или секунды без суффикса.
pub fn parse_interval(s: &str) -> Result<u64> {
    let s = s.trim();
    if s.is_empty() {
        bail!("empty interval");
    }
    let (num, mult) = match s.as_bytes().last().copied() {
        Some(b's') | Some(b'S') => (&s[..s.len() - 1], 1u64),
        Some(b'm') | Some(b'M') => (&s[..s.len() - 1], 60u64),
        Some(b'h') | Some(b'H') => (&s[..s.len() - 1], 3600u64),
        _ => (s, 1u64),
    };
    let value: u64 = num
        .trim()
        .parse()
        .with_context(|| format!("invalid interval: {s}"))?;
    if value == 0 {
        bail!("interval must be positive: {s}");
    }
    Ok(value.saturating_mul(mult))
}

fn parse_languages(s: &str) -> Result<Vec<String>> {
    let out: Vec<String> = s
        .split(',')
        .map(|x| x.trim().to_ascii_lowercase())
        .filter(|x| !x.is_empty())
        .collect();
    if out.is_empty() {
        bail!("--lang must contain at least one language");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_overrides_config() {
        let dir = std::env::temp_dir().join(format!("appspec-site-cfg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cfg_path = dir.join("site.toml");
        std::fs::write(
            &cfg_path,
            "[site]\ntitle = \"From file\"\npage_size = 10\nlanguages = [\"ru\"]\n",
        )
        .unwrap();
        let args = BuildArgs {
            config: Some(cfg_path.clone()),
            page_size: Some(25),
            lang: Some("en,ru".into()),
            ..Default::default()
        };
        let cfg = Config::load(&args).unwrap();
        assert_eq!(cfg.title, "From file");
        assert_eq!(cfg.page_size, 25);
        assert_eq!(cfg.languages, vec!["en", "ru"]);
        assert_eq!(cfg.runtime_refresh_secs, 3600, "default refresh is 60m");
        assert!(cfg.runtime_enabled);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ipns_source_maps_to_gateway() {
        let args = BuildArgs {
            source: Some("ipns://k51test".into()),
            ipns_gateway: Some("https://dweb.link".into()),
            ..Default::default()
        };
        let cfg = Config::load(&args).unwrap();
        assert_eq!(cfg.source.kind, "ipns");
        assert_eq!(cfg.source.ipns.as_deref(), Some("k51test"));
        assert_eq!(
            cfg.source.url.as_deref(),
            Some("https://dweb.link/ipns/k51test")
        );
        assert_eq!(
            cfg.runtime_source.as_deref(),
            Some("https://dweb.link/ipns/k51test")
        );
        assert_eq!(cfg.runtime_kind, "ipns");
    }

    #[test]
    fn https_site_uses_only_https_runtime_gateways() {
        let args = BuildArgs {
            source: Some("ipns://k51test".into()),
            ipns_gateway: Some("http://127.0.0.1:38080,https://gateway.example".into()),
            base_url: Some("https://user.github.io/appspec".into()),
            ..Default::default()
        };
        let cfg = Config::load(&args).unwrap();
        assert_eq!(
            cfg.runtime_sources,
            vec!["https://gateway.example/ipns/k51test"]
        );

        let proxied = BuildArgs {
            runtime_proxy: Some("https://proxy.example/fetch?url={url}".into()),
            ..args.clone()
        };
        let cfg = Config::load(&proxied).unwrap();
        assert_eq!(cfg.runtime_sources.len(), 2);
        assert_eq!(
            cfg.runtime_proxy.as_deref(),
            Some("https://proxy.example/fetch?url={url}")
        );

        let http = BuildArgs {
            base_url: Some("http://localhost:8080".into()),
            ..args
        };
        let cfg = Config::load(&http).unwrap();
        assert_eq!(cfg.runtime_sources.len(), 2);
    }

    #[test]
    fn gateway_list_order_is_preserved_and_deduplicated() {
        let args = BuildArgs {
            source: Some("ipns://k51test".into()),
            ipns_gateway: Some(
                "http://127.0.0.1:8080/,https://ipfs.io,http://127.0.0.1:8080,https://dweb.link"
                    .into(),
            ),
            base_url: Some("http://localhost:8080".into()),
            ..Default::default()
        };
        let cfg = Config::load(&args).unwrap();
        assert_eq!(
            cfg.source.ipns_gateway.as_deref(),
            Some("http://127.0.0.1:8080,https://ipfs.io,https://dweb.link")
        );
        assert_eq!(
            cfg.source.url.as_deref(),
            Some("http://127.0.0.1:8080/ipns/k51test")
        );
        assert_eq!(
            cfg.runtime_sources,
            vec![
                "http://127.0.0.1:8080/ipns/k51test",
                "https://ipfs.io/ipns/k51test",
                "https://dweb.link/ipns/k51test",
            ]
        );

        let https = BuildArgs {
            base_url: Some("https://user.github.io/appspec".into()),
            ..args.clone()
        };
        let cfg_https = Config::load(&https).unwrap();
        assert_eq!(
            cfg_https.runtime_sources,
            vec![
                "https://ipfs.io/ipns/k51test",
                "https://dweb.link/ipns/k51test",
            ],
            "HTTP gateway is filtered from browser runtime on HTTPS unless proxied"
        );
        let proxied = BuildArgs {
            runtime_proxy: Some("https://proxy.example/fetch?url={url}".into()),
            ..https
        };
        let cfg_proxied = Config::load(&proxied).unwrap();
        assert_eq!(
            cfg_proxied.runtime_sources.first().map(String::as_str),
            Some("http://127.0.0.1:8080/ipns/k51test")
        );
    }

    #[test]
    fn config_ipfs_source_and_gateway_alias() {
        let dir =
            std::env::temp_dir().join(format!("appspec-site-ipfs-src-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let cfg_path = dir.join("site.toml");
        std::fs::write(
            &cfg_path,
            "[source]\nkind = \"ipfs\"\nipfs = \"bafkreitest\"\ngateway = \"http://127.0.0.1:8080, https://ipfs.io\"\n",
        )
        .unwrap();
        let args = BuildArgs {
            config: Some(cfg_path.clone()),
            ..Default::default()
        };
        let cfg = Config::load(&args).unwrap();
        assert_eq!(cfg.source.kind, "ipfs");
        assert_eq!(cfg.source.ipfs.as_deref(), Some("bafkreitest"));
        assert_eq!(cfg.runtime_kind, "ipfs");
        assert_eq!(
            cfg.source.url.as_deref(),
            Some("http://127.0.0.1:8080/ipfs/bafkreitest")
        );
        assert_eq!(
            cfg.runtime_sources,
            vec![
                "http://127.0.0.1:8080/ipfs/bafkreitest",
                "https://ipfs.io/ipfs/bafkreitest",
            ]
        );

        let bad = BuildArgs {
            source: Some("ipns://k51test".into()),
            ipns_gateway: Some("ftp://127.0.0.1:8080".into()),
            ..Default::default()
        };
        assert!(Config::load(&bad).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn http_gateway_url_gets_ordered_fallbacks() {
        let args = BuildArgs {
            source: Some("https://ipfs.filebase.io/ipns/k51test".into()),
            ..Default::default()
        };
        let cfg = Config::load(&args).unwrap();
        assert_eq!(cfg.source.kind, "http");
        assert_eq!(
            cfg.source.url.as_deref(),
            Some("https://ipfs.filebase.io/ipns/k51test")
        );
        assert_eq!(
            cfg.runtime_sources,
            vec![
                "https://ipfs.filebase.io/ipns/k51test",
                "https://ipfs.io/ipns/k51test",
            ]
        );

        assert_eq!(
            http_source_bases(
                "https://ipfs.filebase.io/ipfs/bafkreitest/",
                "https://dweb.link,https://ipfs.io"
            ),
            vec![
                "https://ipfs.filebase.io/ipfs/bafkreitest",
                "https://dweb.link/ipfs/bafkreitest",
                "https://ipfs.io/ipfs/bafkreitest",
            ]
        );
        assert_eq!(
            http_source_bases("https://repo.example.org", "https://dweb.link"),
            vec!["https://repo.example.org"]
        );
        assert_eq!(
            gateway_url_target("https://gw.example/ipns/k51test"),
            Some(("ipns", "k51test".to_string()))
        );
        assert_eq!(
            gateway_url_target("https://gw.example/ipfs/bafkreitest"),
            Some(("ipfs", "bafkreitest".to_string()))
        );
        assert!(gateway_url_target("https://gw.example/repo").is_none());
    }

    #[test]
    fn no_runtime_disables_runtime() {
        let args = BuildArgs {
            no_runtime: true,
            root: Some(PathBuf::from("/tmp")),
            ..Default::default()
        };
        let cfg = Config::load(&args).unwrap();
        assert!(!cfg.runtime_enabled);
        assert!(cfg.runtime_source.is_none());
    }

    #[test]
    fn interval_parsing() {
        assert_eq!(parse_interval("60m").unwrap(), 3600);
        assert_eq!(parse_interval("1h").unwrap(), 3600);
        assert_eq!(parse_interval("30s").unwrap(), 30);
        assert_eq!(parse_interval("90").unwrap(), 90);
        assert!(parse_interval("0m").is_err());
        assert!(parse_interval("abc").is_err());
    }
}
