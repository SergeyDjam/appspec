//! Read-only HTTP gateway над встроенным IPFS backend.
//!
//! Безопасность: TCP только на loopback (`127.0.0.1` / `::1` / `localhost`)
//! либо Unix-сокет; публичный bind запрещён. Только чтение:
//! - `GET /ipfs/<cid>` — содержимое блока (raw/dag-pb file);
//! - `GET /ipns/<name>` и `GET /ipns/<name>/index.json` — содержимое,
//!   на которое указывает локальная IPNS-запись;
//! - `GET|POST /api/v0/name/resolve?arg=<name>` — `{"Path":"/ipfs/<cid>"}`.
//!
//! Формат путей совместим с gateway fallback клиента `appspec`.

use anyhow::{bail, Context, Result};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, ToSocketAddrs};
use std::path::Path;

use super::ipfs_embedded::EmbeddedStore;

const MAX_REQUEST_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl HttpResponse {
    fn ok(content_type: &'static str, body: Vec<u8>) -> Self {
        Self {
            status: 200,
            content_type,
            body,
        }
    }
    fn not_found() -> Self {
        Self {
            status: 404,
            content_type: "text/plain; charset=utf-8",
            body: b"not found\n".to_vec(),
        }
    }
    fn bad_request() -> Self {
        Self {
            status: 400,
            content_type: "text/plain; charset=utf-8",
            body: b"bad request\n".to_vec(),
        }
    }
    fn method_not_allowed() -> Self {
        Self {
            status: 405,
            content_type: "text/plain; charset=utf-8",
            body: b"method not allowed\n".to_vec(),
        }
    }
    fn status_text(&self) -> &'static str {
        match self.status {
            200 => "OK",
            400 => "Bad Request",
            404 => "Not Found",
            405 => "Method Not Allowed",
            _ => "Error",
        }
    }
}

/// Разрешить только loopback TCP-адрес. `0.0.0.0`, `::` и любые внешние
/// адреса запрещены; `localhost` резолвится и проверяется по всем адресам.
pub fn parse_loopback_listen(value: &str) -> Result<SocketAddr> {
    let raw = value.trim();
    if raw.is_empty() {
        bail!("gateway: empty --listen address");
    }
    if let Ok(addr) = raw.parse::<SocketAddr>() {
        if !addr.ip().is_loopback() {
            bail!(
                "gateway: refusing to listen on non-loopback address {} \
                 (allowed: 127.0.0.1, ::1, localhost, or --unix PATH)",
                addr
            );
        }
        return Ok(addr);
    }
    let addrs: Vec<SocketAddr> = raw
        .to_socket_addrs()
        .with_context(|| format!("gateway: resolving listen address `{raw}`"))?
        .collect();
    if addrs.is_empty() {
        bail!("gateway: cannot resolve listen address `{raw}`");
    }
    if let Some(bad) = addrs.iter().find(|a| !a.ip().is_loopback()) {
        bail!(
            "gateway: refusing to listen on non-loopback address {} \
             (allowed: 127.0.0.1, ::1, localhost, or --unix PATH)",
            bad
        );
    }
    Ok(addrs[0])
}

pub fn serve_tcp(store: EmbeddedStore, addr: SocketAddr) -> Result<()> {
    let listener =
        TcpListener::bind(addr).with_context(|| format!("gateway: binding TCP {}", addr))?;
    let local = listener.local_addr()?;
    eprintln!("listening: http://{}", local);
    serve_tcp_listener(store, listener)
}

fn serve_tcp_listener(store: EmbeddedStore, listener: TcpListener) -> Result<()> {
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(30)));
                let _ = handle_connection(&store, &mut stream);
            }
            Err(e) => {
                eprintln!("warning: gateway accept failed: {e}");
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
pub fn serve_unix(store: EmbeddedStore, path: &Path) -> Result<()> {
    use std::os::unix::fs::FileTypeExt;
    use std::os::unix::net::UnixListener;

    if path.exists() {
        let meta = std::fs::symlink_metadata(path)
            .with_context(|| format!("gateway: checking {}", path.display()))?;
        if meta.file_type().is_socket() {
            std::fs::remove_file(path)
                .with_context(|| format!("gateway: removing stale socket {}", path.display()))?;
        } else {
            bail!(
                "gateway: {} exists and is not a socket; refusing to remove it",
                path.display()
            );
        }
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let listener = UnixListener::bind(path)
        .with_context(|| format!("gateway: binding Unix socket {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    eprintln!("listening: unix:{}", path.display());
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(30)));
                let _ = handle_connection(&store, &mut stream);
            }
            Err(e) => {
                eprintln!("warning: gateway accept failed: {e}");
            }
        }
    }
    Ok(())
}

#[cfg(not(unix))]
pub fn serve_unix(_store: EmbeddedStore, _path: &Path) -> Result<()> {
    bail!("gateway: Unix sockets are only supported on Unix")
}

fn handle_connection<S: Read + Write>(store: &EmbeddedStore, stream: &mut S) -> Result<()> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        if buf.len() >= MAX_REQUEST_BYTES {
            write_response(stream, &HttpResponse::bad_request())?;
            return Ok(());
        }
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.windows(2).any(|w| w == b"\n\n") {
            break;
        }
    }
    if buf.is_empty() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&buf);
    let line = text.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let resp = if method.is_empty() || target.is_empty() {
        HttpResponse::bad_request()
    } else {
        handle_request(store, method, target)
    };
    write_response(stream, &resp)
}

fn write_response<S: Write>(stream: &mut S, resp: &HttpResponse) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        resp.status,
        resp.status_text(),
        resp.content_type,
        resp.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&resp.body)?;
    stream.flush()?;
    Ok(())
}

/// Обработка одного запроса без сети (тестируемо напрямую).
pub fn handle_request(store: &EmbeddedStore, method: &str, target: &str) -> HttpResponse {
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    if path == "/api/v0/name/resolve" {
        if method != "GET" && method != "POST" {
            return HttpResponse::method_not_allowed();
        }
        // read-only API: тело не читается; POST с Content-Length: 0 допустим.
        let Some(arg) = query.and_then(|q| query_param(q, "arg")) else {
            return HttpResponse::bad_request();
        };
        let name = percent_decode(&arg).unwrap_or(arg);
        return match store.name_resolve(&name) {
            Ok(cid) => {
                let body = serde_json::json!({ "Path": format!("/ipfs/{cid}") });
                HttpResponse::ok(
                    "application/json",
                    serde_json::to_vec(&body).unwrap_or_default(),
                )
            }
            Err(_) => HttpResponse::not_found(),
        };
    }

    if method != "GET" {
        return HttpResponse::method_not_allowed();
    }

    if let Some(rest) = path.strip_prefix("/ipfs/") {
        let rest = rest.trim_end_matches('/');
        if rest.is_empty() || rest.contains('/') {
            return HttpResponse::not_found();
        }
        let cid = percent_decode(rest).unwrap_or_else(|| rest.to_string());
        return match store.cat(&cid) {
            Ok(bytes) => HttpResponse::ok("application/octet-stream", bytes),
            Err(_) => HttpResponse::not_found(),
        };
    }

    if let Some(rest) = path.strip_prefix("/ipns/") {
        let rest = rest.trim_end_matches('/');
        if rest.is_empty() {
            return HttpResponse::not_found();
        }
        let (name_raw, rel) = match rest.split_once('/') {
            Some((n, r)) => (n, Some(r)),
            None => (rest, None),
        };
        if let Some(rel) = rel {
            if rel != "index.json" {
                return HttpResponse::not_found();
            }
        }
        let name = percent_decode(name_raw).unwrap_or_else(|| name_raw.to_string());
        let cid = match store.name_resolve(&name) {
            Ok(c) => c,
            Err(_) => return HttpResponse::not_found(),
        };
        return match store.cat(&cid) {
            Ok(bytes) => HttpResponse::ok("application/octet-stream", bytes),
            Err(_) => HttpResponse::not_found(),
        };
    }

    HttpResponse::not_found()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(v.to_string());
        }
    }
    None
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return None;
                }
                let hi = hex_val(bytes[i + 1])?;
                let lo = hex_val(bytes[i + 2])?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn setup() -> (TempDir, EmbeddedStore, String, String) {
        let tmp = TempDir::new().unwrap();
        let store = EmbeddedStore::new(tmp.path().join("ipfs"));
        let data = b"{\"schema\":1}";
        let cid = store.add_bytes(data, true).unwrap();
        let name = store.name_publish("testkey", &cid).unwrap();
        (tmp, store, cid, name)
    }

    #[test]
    fn loopback_validation() {
        assert!(parse_loopback_listen("127.0.0.1:8844").is_ok());
        assert!(parse_loopback_listen("127.0.0.1:0").is_ok());
        assert!(parse_loopback_listen("[::1]:8844").is_ok());
        assert!(parse_loopback_listen("localhost:8844").is_ok());
        assert!(parse_loopback_listen("0.0.0.0:8844").is_err());
        assert!(parse_loopback_listen("[::]:8844").is_err());
        assert!(parse_loopback_listen("192.168.1.10:8844").is_err());
    }

    #[test]
    fn http_routes() {
        let (_tmp, store, cid, name) = setup();

        let r = handle_request(&store, "GET", &format!("/ipfs/{cid}"));
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"{\"schema\":1}");

        let r = handle_request(&store, "GET", &format!("/ipns/{name}"));
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"{\"schema\":1}");

        let r = handle_request(&store, "GET", &format!("/ipns/{name}/index.json"));
        assert_eq!(r.status, 200);
        assert_eq!(r.body, b"{\"schema\":1}");

        let r = handle_request(&store, "POST", &format!("/api/v0/name/resolve?arg={name}"));
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["Path"], format!("/ipfs/{cid}"));

        assert_eq!(
            handle_request(&store, "GET", "/ipfs/bafkreimissing").status,
            404
        );
        assert_eq!(handle_request(&store, "GET", "/ipns/missing").status, 404);
        assert_eq!(
            handle_request(&store, "POST", &format!("/ipfs/{cid}")).status,
            405
        );
        assert_eq!(handle_request(&store, "GET", "/elsewhere").status, 404);
    }

    #[test]
    fn http_socket_roundtrip() {
        use std::io::{Read, Write};
        use std::net::TcpStream;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let (_tmp, store, cid, _name) = setup();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = handle_connection(&store, &mut stream);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        let mut stream = TcpStream::connect(addr).unwrap();
        let req = format!("GET /ipfs/{cid} HTTP/1.1\r\nHost: x\r\n\r\n");
        stream.write_all(req.as_bytes()).unwrap();
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).unwrap();
        let text = String::from_utf8_lossy(&resp);
        assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
        assert!(text.contains("{\"schema\":1}"), "{text}");
        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();
    }
}
