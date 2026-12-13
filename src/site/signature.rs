//! ed25519 + JCS проверка подписи `index.json`.
//!
//! Логика перенесена из `appspec/src/repo/sign.rs` без изменений формата:
//! `"signature": "ed25519:<hex(64B)>"`, канонизация копии индекса без поля
//! `signature`. После слияния модуль заменяется импортом `crate::repo::sign`.

use anyhow::{bail, Context, Result};
use ed25519_dalek::{Signature, SigningKey, Verifier, VerifyingKey};
use serde_json::Value;
use std::path::Path;

pub const SIG_PREFIX: &str = "ed25519:";

pub type TrustedKey = (String, VerifyingKey);

pub fn jcs_canonicalize(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    jcs_write(v, &mut out);
    out
}

fn jcs_write(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.extend_from_slice(i.to_string().as_bytes());
            } else if let Some(u) = n.as_u64() {
                out.extend_from_slice(u.to_string().as_bytes());
            } else if let Some(f) = n.as_f64() {
                out.extend_from_slice(format_ecma_number(f).as_bytes());
            }
        }
        Value::String(s) => jcs_write_string(s, out),
        Value::Array(arr) => {
            out.push(b'[');
            for (i, x) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                jcs_write(x, out);
            }
            out.push(b']');
        }
        Value::Object(map) => {
            out.push(b'{');
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                jcs_write_string(k, out);
                out.push(b':');
                jcs_write(&map[*k], out);
            }
            out.push(b'}');
        }
    }
}

fn jcs_write_string(s: &str, out: &mut Vec<u8>) {
    out.push(b'"');
    for c in s.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\x08' => out.extend_from_slice(b"\\b"),
            '\x0c' => out.extend_from_slice(b"\\f"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 => {
                out.extend_from_slice(format!("\\u{:04x}", c as u32).as_bytes());
            }
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out.push(b'"');
}

fn format_ecma_number(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e21 {
        format!("{}", f as i64)
    } else {
        format!("{}", f)
    }
}

pub fn canonical_index_bytes(index_text: &str) -> Result<Vec<u8>> {
    let mut v: Value = serde_json::from_str(index_text).context("index.json is not valid JSON")?;
    if let Some(obj) = v.as_object_mut() {
        obj.remove("signature");
    }
    Ok(jcs_canonicalize(&v))
}

/// Подпись детерминированного ключа — только для тестовых фикстур.
pub fn sign_index(index_text: &str, key: &SigningKey) -> Result<String> {
    let canon = canonical_index_bytes(index_text)?;
    let sig = ed25519_dalek::Signer::sign(key, &canon);
    Ok(format!("{}{}", SIG_PREFIX, hex::encode(sig.to_bytes())))
}

pub fn parse_pubkey(s: &str) -> Result<VerifyingKey> {
    let hex_part = s.trim().strip_prefix(SIG_PREFIX).unwrap_or(s.trim());
    let bytes = hex::decode(hex_part).context("public key is not valid hex")?;
    if bytes.len() != 32 {
        bail!("public key must be 32 bytes, got {}", bytes.len());
    }
    let arr: [u8; 32] = bytes.as_slice().try_into().unwrap();
    VerifyingKey::from_bytes(&arr).map_err(|e| anyhow::anyhow!("invalid public key: {e}"))
}

pub fn pubkey_to_string(key: &VerifyingKey) -> String {
    format!("{}{}", SIG_PREFIX, hex::encode(key.as_bytes()))
}

/// Загрузить trusted keys: файл с `ed25519:<hex>` или TOML с `[[keys]]`.
pub fn load_trusted_keys(paths: &[std::path::PathBuf]) -> Result<Vec<TrustedKey>> {
    let mut out = Vec::new();
    for p in paths {
        if !p.is_file() {
            bail!("--trusted-key not found: {}", p.display());
        }
        let text =
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
        if let Ok(v) = toml::from_str::<toml::Value>(&text) {
            if let Some(arr) = v.get("keys").and_then(|x| x.as_array()) {
                for entry in arr {
                    let name = entry
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("?")
                        .to_string();
                    let pk = entry
                        .get("pubkey")
                        .and_then(|x| x.as_str())
                        .ok_or_else(|| anyhow::anyhow!("{}: key without pubkey", p.display()))?;
                    out.push((name, parse_pubkey(pk)?));
                }
                continue;
            }
        }
        out.push((format!("cli:{}", p.display()), parse_pubkey(&text)?));
    }
    Ok(out)
}

pub fn verify_index(index_text: &str, pubkey: &VerifyingKey) -> Result<()> {
    let v: Value = serde_json::from_str(index_text).context("index.json is not valid JSON")?;
    let sig_str = v.get("signature").and_then(|s| s.as_str()).unwrap_or("");
    if sig_str.is_empty() {
        bail!("index.json is not signed");
    }
    let hex_sig = sig_str
        .strip_prefix(SIG_PREFIX)
        .ok_or_else(|| anyhow::anyhow!("unsupported signature algorithm"))?;
    let bytes = hex::decode(hex_sig).context("signature is not valid hex")?;
    if bytes.len() != 64 {
        bail!("signature must be 64 bytes, got {}", bytes.len());
    }
    let sig = Signature::from_bytes(bytes.as_slice().try_into().unwrap());
    let canon = canonical_index_bytes(index_text)?;
    pubkey
        .verify(&canon, &sig)
        .map_err(|e| anyhow::anyhow!("signature mismatch: {e}"))
}

/// Fail-closed: если есть trusted keys, неподписанный индекс отвергается.
pub fn verify_remote_index(
    index_text: &str,
    trusted: &[TrustedKey],
    allow_unsigned: bool,
) -> Result<()> {
    if trusted.is_empty() {
        return Ok(());
    }
    let v: Value = serde_json::from_str(index_text).context("index.json is not valid JSON")?;
    let sig_str = v.get("signature").and_then(|s| s.as_str()).unwrap_or("");
    if sig_str.is_empty() {
        if allow_unsigned {
            eprintln!("warning: unsigned index accepted via --allow-unsigned");
            return Ok(());
        }
        bail!("signature required: index.json is not signed (use --allow-unsigned to override)");
    }
    for (_, key) in trusted {
        if verify_index(index_text, key).is_ok() {
            return Ok(());
        }
    }
    bail!(
        "signature mismatch: none of {} trusted key(s) verifies index.json",
        trusted.len()
    );
}

/// Тестовая helper-функция: детерминированный signing key из 32 байт.
pub fn test_key(byte: u8) -> SigningKey {
    SigningKey::from_bytes(&[byte; 32])
}

/// Проверка, что путь ключа/readable — не пустой (используется в диагностике).
pub fn describe_key_path(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_and_verify_roundtrip() {
        let key = test_key(7);
        let index = r#"{"schema":1,"packages":{},"signature":""}"#;
        let sig = sign_index(index, &key).unwrap();
        let signed = index.replace("\"signature\":\"\"", &format!("\"signature\":\"{sig}\""));
        verify_index(&signed, &key.verifying_key()).unwrap();
    }

    #[test]
    fn tampered_index_fails() {
        let key = test_key(7);
        let index = r#"{"schema":1,"packages":{},"signature":""}"#;
        let sig = sign_index(index, &key).unwrap();
        let signed = index.replace("\"signature\":\"\"", &format!("\"signature\":\"{sig}\""));
        let tampered = signed.replace("\"schema\":1", "\"schema\":2");
        assert!(verify_index(&tampered, &key.verifying_key()).is_err());
    }
}
