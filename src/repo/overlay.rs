//! Overlay/repo URL helpers.
//!
//! Поддержаны HTTP-совместимые overlay-схемы:
//! - `ygg://[ipv6]:port/path` (Yggdrasil);
//! - `yggdrasil://...` (alias);
//! - `mycelium://[ipv6]:port/path` (Mycelium).
//!
//! Они нормализуются в обычный `http://[ipv6]:port/path`: overlay-сети дают
//! маршрутизируемый IPv6, поэтому отдельный транспорт не нужен.
//! `onion://` и `i2p://` требуют proxy (SOCKS5/HTTP) и пока возвращают
//! понятную ошибку.

use anyhow::{bail, Context, Result};

pub fn scheme_of(url: &str) -> Option<&str> {
    url.split_once("://").map(|(s, _)| s)
}

pub fn is_overlay_url(url: &str) -> bool {
    matches!(
        scheme_of(url).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("ygg" | "yggdrasil" | "mycelium" | "onion" | "i2p")
    )
}

pub fn is_http_like(url: &str) -> bool {
    matches!(
        scheme_of(url).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("http" | "https" | "ygg" | "yggdrasil" | "mycelium" | "onion" | "i2p")
    )
}

/// Схемы, допустимые в `source.url` профилей.
pub fn is_profile_url(url: &str) -> bool {
    matches!(
        scheme_of(url).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("http" | "https" | "ygg" | "yggdrasil" | "mycelium")
    )
}

pub fn is_url_like(s: &str) -> bool {
    is_http_like(s)
        || s.starts_with("ipfs://")
        || s.starts_with("ipns://")
        || s.starts_with("oci://")
}

/// Нормализовать HTTP-совместимый origin (включая ygg/mycelium) в `http(s)://`.
pub fn normalize_http_url(url: &str) -> Result<String> {
    let trimmed = url.trim();
    let scheme = scheme_of(trimmed)
        .ok_or_else(|| anyhow::anyhow!("unsupported URL (expected scheme://...): {url}"))?
        .to_ascii_lowercase();
    match scheme.as_str() {
        "http" | "https" => Ok(trimmed.to_string()),
        "ygg" | "yggdrasil" | "mycelium" => {
            let rest = trimmed
                .split_once("://")
                .map(|(_, r)| r)
                .unwrap_or_default();
            let (authority, path) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, "/"),
            };
            validate_overlay_authority(authority, trimmed)?;
            Ok(format!("http://{}{}", authority, path))
        }
        "onion" => bail!(
            "onion:// URL `{}` requires a SOCKS5 proxy (not implemented yet); \
             use an HTTP(S) reverse proxy or `http://...`",
            url
        ),
        "i2p" => bail!(
            "i2p:// URL `{}` requires an HTTP proxy (not implemented yet); \
             use an HTTP(S) reverse proxy or `http://...`",
            url
        ),
        other => bail!(
            "unsupported URL scheme `{}://` (expected http, https, ygg, mycelium): {}",
            other,
            url
        ),
    }
}

/// Разобрать `authority` (`host:port`, `[ipv6]:port`, `[ipv6]`) на
/// `(host_without_brackets, port)`. Используется HTTP-клиентами.
pub fn split_host_port(authority: &str, default_port: u16, url: &str) -> Result<(String, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, tail)) = rest.split_once(']') else {
            bail!("missing `]` in IPv6 host in {url}");
        };
        if host.is_empty() {
            bail!("empty host in {url}");
        }
        let port = if tail.is_empty() {
            default_port
        } else if let Some(p) = tail.strip_prefix(':') {
            p.parse::<u16>().context("invalid port")?
        } else {
            bail!("invalid authority `{authority}` in {url}");
        };
        return Ok((host.to_string(), port));
    }
    if authority.is_empty() {
        bail!("empty host in {url}");
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => (h, p.parse::<u16>().context("invalid port")?),
        _ => (authority, default_port),
    };
    if host.is_empty() {
        bail!("empty host in {url}");
    }
    Ok((host.to_string(), port))
}

/// `repo serve --listen`: принять `ygg://[addr]:port` / `mycelium://[addr]:port`
/// и вернуть `[addr]:port` для `TcpListener::bind`. Обычные адреса
/// (`127.0.0.1:8080`, `[::1]:8080`) возвращаются как есть.
pub fn normalize_listen_addr(listen: &str) -> Result<String> {
    if !is_overlay_url(listen) {
        return Ok(listen.trim().to_string());
    }
    let normalized = normalize_http_url(listen)?;
    let rest = normalized
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or_default();
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if !path.is_empty() && path != "/" {
        bail!("listen address `{listen}` must not contain a path (got `{path}`)");
    }
    if authority.is_empty() {
        bail!("listen address `{listen}` has no host");
    }
    Ok(authority.to_string())
}

fn validate_overlay_authority(authority: &str, url: &str) -> Result<()> {
    if authority.is_empty() {
        bail!("overlay URL `{url}`: missing IPv6 address");
    }
    if !authority.starts_with('[') {
        bail!(
            "overlay URL `{url}`: expected bracketed IPv6 address, e.g. \
             `ygg://[200:...]:8844/repo` or `mycelium://[4xx:...]/repo`"
        );
    }
    let Some(end) = authority.find(']') else {
        bail!("overlay URL `{url}`: missing closing `]` in IPv6 address");
    };
    let host = &authority[1..end];
    if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c == '/') {
        bail!("overlay URL `{url}`: invalid IPv6 address `{host}`");
    }
    if !host.contains(':') {
        bail!("overlay URL `{url}`: `{host}` is not an IPv6 address");
    }
    let rest = &authority[end + 1..];
    if !rest.is_empty() {
        let Some(port_str) = rest.strip_prefix(':') else {
            bail!("overlay URL `{url}`: unexpected text after `]` in `{authority}`");
        };
        let port: u16 = port_str
            .parse()
            .map_err(|_| anyhow::anyhow!("overlay URL `{url}`: invalid port `{port_str}`"))?;
        if port == 0 {
            bail!("overlay URL `{url}`: port must be non-zero");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_ygg_and_mycelium() {
        assert_eq!(
            normalize_http_url("ygg://[200:abcd::1]:8844/repo").unwrap(),
            "http://[200:abcd::1]:8844/repo"
        );
        assert_eq!(
            normalize_http_url("yggdrasil://[200::1]/repo").unwrap(),
            "http://[200::1]/repo"
        );
        assert_eq!(
            normalize_http_url("mycelium://[4xx::2]:8080").unwrap(),
            "http://[4xx::2]:8080/"
        );
        assert_eq!(
            normalize_http_url("https://repo.example/x").unwrap(),
            "https://repo.example/x"
        );
        assert_eq!(
            normalize_listen_addr("ygg://[200::1]:8844").unwrap(),
            "[200::1]:8844"
        );
        assert_eq!(
            normalize_listen_addr("mycelium://[4xx::1]").unwrap(),
            "[4xx::1]"
        );
        assert_eq!(
            normalize_listen_addr("127.0.0.1:8080").unwrap(),
            "127.0.0.1:8080"
        );
        assert!(normalize_listen_addr("ygg://[200::1]:8844/repo").is_err());
    }

    #[test]
    fn rejects_bad_overlay_urls_and_requires_proxy_for_onion_i2p() {
        assert!(normalize_http_url("ygg://200::1:8844/repo").is_err());
        assert!(normalize_http_url("ygg://[200::1]:abc/repo").is_err());
        assert!(normalize_http_url("ygg://[not-ipv6]:8844/repo").is_err());
        assert!(normalize_http_url("onion://abc.onion/repo")
            .unwrap_err()
            .to_string()
            .contains("SOCKS5"));
        assert!(normalize_http_url("i2p://abc.i2p/repo")
            .unwrap_err()
            .to_string()
            .contains("HTTP proxy"));
    }

    #[test]
    fn classifies_urls() {
        assert!(is_overlay_url("ygg://[200::1]/repo"));
        assert!(is_overlay_url("mycelium://[4xx::1]/repo"));
        assert!(is_url_like("ygg://[200::1]/repo"));
        assert!(is_http_like("mycelium://[4xx::1]/repo"));
        assert!(!is_http_like("ipfs://bafy"));
        assert!(is_profile_url("ygg://[200::1]/repo"));
        assert!(!is_profile_url("onion://abc.onion/repo"));
    }
}
