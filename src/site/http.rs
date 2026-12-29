//! Минимальный HTTP(S)-клиент для `--from` и IPNS-gateway.
//!
//! Без async и keep-alive; один GET на соединение. HTTP/1.1,
//! `Connection: close`, `Content-Length`. HTTPS — rustls + webpki-roots
//! (тот же стек, что `appspec repo serve`).

use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ATTEMPTS: usize = 3;
const RETRY_BASE_MS: u64 = 500;
const MAX_RETRY_AFTER_SECS: u64 = 5;

trait ReadWrite: Read + Write {}
impl<T: Read + Write> ReadWrite for T {}

fn tls_config() -> Result<Arc<rustls::ClientConfig>> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(config.clone());
    }
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let config = Arc::new(config);
    let _ = CONFIG.set(config.clone());
    Ok(config)
}

fn connect(host: &str, port: u16, tls: bool) -> Result<Box<dyn ReadWrite>> {
    let tcp =
        TcpStream::connect((host, port)).with_context(|| format!("connecting to {host}:{port}"))?;
    tcp.set_read_timeout(Some(TIMEOUT))?;
    tcp.set_write_timeout(Some(TIMEOUT))?;
    if !tls {
        return Ok(Box::new(tcp));
    }
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| anyhow::anyhow!("invalid TLS server name {host}: {e}"))?;
    let conn = rustls::ClientConnection::new(tls_config()?, server_name)
        .context("building TLS connection")?;
    Ok(Box::new(rustls::StreamOwned::new(conn, tcp)))
}

/// `Ok(None)` означает 404: файл в репозитории отсутствует.
pub fn get(url: &str) -> Result<Option<Vec<u8>>> {
    let mut current = url.to_string();
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..8 {
        if seen.contains(&current) {
            bail!("GET {url}: redirect loop at {current}");
        }
        seen.push(current.clone());
        let (status, headers, mut body) = request_with_retry(&current, "GET")?;

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let loc = headers
                .iter()
                .find(|(k, _)| k == "location")
                .map(|(_, v)| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("GET {current}: HTTP {status} without Location"))?;
            current = resolve_redirect(&current, loc)?;
            continue;
        }

        if status == 404 {
            return Ok(None);
        }
        if status != 200 {
            let text = String::from_utf8_lossy(&body);
            let hint = if (status == 403 || status == 429) && current.contains("inbrowser.link") {
                "\n  browser-only service-worker gateway: use a raw IPFS gateway URL \
                 (--source https://<gateway>/ipns/<name> or APPSPEC_IPNS_GATEWAY)"
            } else {
                ""
            };
            let snippet = body_snippet(&text);
            bail!(
                "GET {current}: HTTP {status}{}{}",
                if snippet.is_empty() {
                    String::new()
                } else {
                    format!(": {snippet}")
                },
                hint
            );
        }

        if let Some((_, value)) = headers.iter().find(|(k, _)| k == "content-length") {
            if let Ok(len) = value.parse::<usize>() {
                if body.len() < len {
                    bail!("GET {current}: short body ({} < {len})", body.len());
                }
                body.truncate(len);
            }
        }
        return Ok(Some(body));
    }
    bail!("GET {url}: too many redirects")
}

type RawResponse = (u16, Vec<(String, String)>, Vec<u8>);

fn is_retryable(status: u16) -> bool {
    status == 408 || status == 425 || status == 429 || (500..=599).contains(&status)
}

/// Short server hint (`Retry-After: N`) or exponential backoff.
///
/// A long Retry-After is returned as `None`: waiting tens of seconds on one
/// rate-limited gateway is worse than failing fast so the caller can try the
/// next gateway in the ordered list.
fn retry_delay(headers: &[(String, String)], attempt: usize) -> Option<Duration> {
    if let Some((_, value)) = headers.iter().find(|(k, _)| k == "retry-after") {
        if let Ok(secs) = value.trim().parse::<u64>() {
            if secs > MAX_RETRY_AFTER_SECS {
                return None;
            }
            return Some(Duration::from_secs(secs));
        }
    }
    let shift = attempt.min(5) as u32;
    Some(Duration::from_millis(
        RETRY_BASE_MS.saturating_mul(1 << shift),
    ))
}

fn host_of(url: &str) -> String {
    url.split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn cooldown_map() -> &'static Mutex<HashMap<String, Instant>> {
    static MAP: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn in_cooldown(host: &str) -> bool {
    let Ok(map) = cooldown_map().lock() else {
        return false;
    };
    map.get(host).is_some_and(|until| Instant::now() < *until)
}

fn set_cooldown(host: &str, duration: Duration) {
    if let Ok(mut map) = cooldown_map().lock() {
        map.insert(host.to_string(), Instant::now() + duration);
    }
}

fn clear_cooldown(host: &str) {
    if let Ok(mut map) = cooldown_map().lock() {
        map.remove(host);
    }
}

fn request_with_retry(url: &str, method: &str) -> Result<RawResponse> {
    // After a gateway answers 429/5xx and retries are exhausted, try it at
    // most once per request for a short period instead of waiting through a
    // full backoff before falling back to the next gateway on every file.
    let host = host_of(url);
    let max_attempts = if in_cooldown(&host) { 1 } else { MAX_ATTEMPTS };
    let mut last_error: Option<anyhow::Error> = None;
    for attempt in 0..max_attempts {
        match request_once(url, method) {
            Ok((status, headers, body)) => {
                if !is_retryable(status) {
                    clear_cooldown(&host);
                    return Ok((status, headers, body));
                }
                if attempt + 1 < max_attempts {
                    if let Some(delay) = retry_delay(&headers, attempt) {
                        if !delay.is_zero() {
                            std::thread::sleep(delay);
                        }
                        continue;
                    }
                }
                let cooldown = headers
                    .iter()
                    .find(|(k, _)| k == "retry-after")
                    .and_then(|(_, v)| v.trim().parse::<u64>().ok())
                    .filter(|s| *s > MAX_RETRY_AFTER_SECS)
                    .map(Duration::from_secs)
                    .unwrap_or(Duration::from_secs(30));
                set_cooldown(&host, cooldown);
                return Ok((status, headers, body));
            }
            Err(e) => {
                last_error = Some(e);
                if attempt + 1 < max_attempts {
                    let delay = Duration::from_millis(RETRY_BASE_MS << attempt.min(5));
                    std::thread::sleep(delay);
                    continue;
                }
                set_cooldown(&host, Duration::from_secs(30));
            }
        }
    }
    Err(last_error.unwrap_or_else(|| anyhow::anyhow!("request to {url} failed")))
}

/// `POST` без тела (например, Kubo API `/api/v0/name/resolve`).
pub fn post(url: &str) -> Result<Option<Vec<u8>>> {
    let (status, _headers, body) = request_with_retry(url, "POST")?;
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        let text = String::from_utf8_lossy(&body);
        let snippet = body_snippet(&text);
        bail!(
            "POST {url}: HTTP {status}{}",
            if snippet.is_empty() {
                String::new()
            } else {
                format!(": {snippet}")
            }
        );
    }
    Ok(Some(body))
}

fn request_once(url: &str, method: &str) -> Result<RawResponse> {
    let (host, port, path, tls) = parse_url(url)?;
    let mut stream = connect(&host, port, tls)?;

    let host_header = if port == default_port(tls) {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: appspec-site/0.1\r\nAccept: */*\r\n{}Connection: close\r\n\r\n",
        if method == "POST" { "Content-Length: 0\r\n" } else { "" }
    );
    stream
        .write_all(req.as_bytes())
        .with_context(|| format!("sending GET {url}"))?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .with_context(|| format!("reading response from {url}"))?;
    let status = parse_status(&status_line)?;

    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }

    let mut body = Vec::new();
    reader.read_to_end(&mut body)?;
    Ok((status, headers, body))
}

fn resolve_redirect(base: &str, location: &str) -> Result<String> {
    let location = location.trim();
    if location.starts_with("http://") || location.starts_with("https://") {
        return Ok(location.to_string());
    }
    let (scheme, rest) = base
        .split_once("://")
        .with_context(|| format!("invalid base URL for redirect: {base}"))?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if let Some(rest) = location.strip_prefix("//") {
        return Ok(format!("{scheme}://{rest}"));
    }
    if location.starts_with('/') {
        return Ok(format!("{scheme}://{authority}{location}"));
    }
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    Ok(format!("{scheme}://{authority}{dir}{location}"))
}

/// Compact error body: prefer `<title>`, otherwise strip tags and whitespace.
fn body_snippet(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let raw = if let Some(start) = lower.find("<title>") {
        let from = start + "<title>".len();
        let rest = &text[from..];
        let rest_lower = rest.to_ascii_lowercase();
        let end = rest_lower.find("</title>").unwrap_or(rest.len());
        rest[..end].to_string()
    } else if lower.contains("<html") || lower.contains("<!doctype") {
        let mut out = String::new();
        let mut in_tag = false;
        for c in text.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => out.push(c),
                _ => {}
            }
        }
        out
    } else {
        text.to_string()
    };
    let compact = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    compact.chars().take(200).collect()
}

pub fn join(base: &str, rel: &str) -> String {
    let mut b = base.trim_end_matches('/').to_string();
    let r = rel.trim_start_matches('/');
    b.push('/');
    b.push_str(r);
    b
}

fn default_port(tls: bool) -> u16 {
    if tls {
        443
    } else {
        80
    }
}

fn parse_url(url: &str) -> Result<(String, u16, String, bool)> {
    let (scheme, rest) = url
        .split_once("://")
        .with_context(|| format!("unsupported URL (expected http(s)://): {url}"))?;
    let (tls, port_default) = match scheme {
        "http" => (false, 80u16),
        "https" => (true, 443u16),
        other => bail!("unsupported URL scheme `{other}://` (expected http or https): {url}"),
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = split_host_port(authority, port_default, url)?;
    Ok((host, port, path.to_string(), tls))
}

fn split_host_port(authority: &str, default_port: u16, url: &str) -> Result<(String, u16)> {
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

fn parse_status(line: &str) -> Result<u16> {
    let mut parts = line.split_whitespace();
    let _proto = parts.next();
    let code = parts
        .next()
        .context("malformed HTTP status line")?
        .parse::<u16>()
        .context("malformed HTTP status code")?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_paths() {
        assert_eq!(
            join("http://h:8080/", "index.json"),
            "http://h:8080/index.json"
        );
        assert_eq!(
            join("http://h:8080/repo", "/packages/a/meta.json"),
            "http://h:8080/repo/packages/a/meta.json"
        );
    }

    #[test]
    fn parses_http_and_https() {
        assert_eq!(
            parse_url("http://example.org/x").unwrap(),
            ("example.org".into(), 80, "/x".into(), false)
        );
        assert_eq!(
            parse_url("https://example.org").unwrap(),
            ("example.org".into(), 443, "/".into(), true)
        );
        assert_eq!(
            parse_url("https://example.org:8443/a/b").unwrap(),
            ("example.org".into(), 8443, "/a/b".into(), true)
        );
        assert!(parse_url("ftp://example.org").is_err());
    }

    #[test]
    fn resolves_redirects() {
        let base = "http://ipfs.filebase.io/ipns/k51/index.json";
        assert_eq!(
            resolve_redirect(base, "https://ipfs.filebase.io/ipns/k51/index.json").unwrap(),
            "https://ipfs.filebase.io/ipns/k51/index.json"
        );
        assert_eq!(
            resolve_redirect(base, "//ipfs.filebase.io/ipns/k51/index.json").unwrap(),
            "http://ipfs.filebase.io/ipns/k51/index.json"
        );
        assert_eq!(
            resolve_redirect(base, "/ipns/k51/index.json").unwrap(),
            "http://ipfs.filebase.io/ipns/k51/index.json"
        );
        assert_eq!(
            resolve_redirect(base, "other.json").unwrap(),
            "http://ipfs.filebase.io/ipns/k51/other.json"
        );
    }

    #[test]
    fn summarizes_html_errors() {
        let html = "<html><head><title>Too Many Requests</title></head><body>429</body></html>";
        assert_eq!(body_snippet(html), "Too Many Requests");
        assert_eq!(body_snippet("<html>\n<body>boom</body></html>"), "boom");
    }

    #[test]
    fn retries_429_when_retry_after_is_short() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for attempt in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                        break;
                    }
                }
                if attempt == 0 {
                    let _ = stream.write_all(
                        b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 4\r\nConnection: close\r\n\r\nslow",
                    );
                } else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    );
                }
            }
        });
        let body = get(&format!("http://127.0.0.1:{port}/x"))
            .unwrap()
            .expect("body");
        assert_eq!(body, b"ok");
        server.join().unwrap();
    }
}
