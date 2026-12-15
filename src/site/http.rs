//! Минимальный HTTP(S)-клиент для `--from` и IPNS-gateway.
//!
//! Без async и keep-alive; один GET на соединение. HTTP/1.1,
//! `Connection: close`, `Content-Length`. HTTPS — rustls + webpki-roots
//! (тот же стек, что `appspec repo serve`).

use anyhow::{bail, Context, Result};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(60);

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
    let (host, port, path, tls) = parse_url(url)?;
    let mut stream = connect(&host, port, tls)?;

    let host_header = if port == default_port(tls) {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: appspec-site/0.1\r\nAccept: */*\r\nConnection: close\r\n\r\n"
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

    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        let mut body = Vec::new();
        let _ = reader.read_to_end(&mut body);
        let text = String::from_utf8_lossy(&body);
        let hint = if (status == 403 || status == 429) && url.contains(".ipns.inbrowser.link") {
            "\n  browser-only service-worker gateway: use a raw IPFS gateway URL \
             (--source https://<gateway>/ipns/<name> or APPSPEC_IPNS_GATEWAY)"
        } else {
            ""
        };
        bail!(
            "GET {url}: HTTP {status}{}{}",
            if text.trim().is_empty() {
                String::new()
            } else {
                format!(": {}", text.trim().chars().take(200).collect::<String>())
            },
            hint
        );
    }

    let mut body = Vec::new();
    reader.read_to_end(&mut body)?;

    if let Some((_, value)) = headers.iter().find(|(k, _)| k == "content-length") {
        if let Ok(len) = value.parse::<usize>() {
            if body.len() < len {
                bail!("GET {url}: short body ({} < {len})", body.len());
            }
            body.truncate(len);
        }
    }
    Ok(Some(body))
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
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().context("invalid port")?),
        None => (authority, port_default),
    };
    if host.is_empty() {
        bail!("empty host in {url}");
    }
    Ok((host.to_string(), port, path.to_string(), tls))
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
}
