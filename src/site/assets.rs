//! Статические ассеты и иконки. Всё вкомпилировано; внешних CDN нет (RD-4).

use anyhow::Result;
use std::path::{Path, PathBuf};

use super::output::write_atomic;

const CSS: &[u8] = include_bytes!("../../assets/site.css");
const LOGO: &[u8] = include_bytes!("../../assets/logo.svg");
const FAVICON: &[u8] = include_bytes!("../../assets/favicon.svg");
const PLACEHOLDER: &[u8] = include_bytes!("../../assets/placeholder.svg");
const RUNTIME_JS: &[u8] = include_bytes!("../../assets/runtime.js");
const SERVICE_WORKER_JS: &[u8] = include_bytes!("../../assets/sw.js");
const SEARCH_JS: &[u8] = include_bytes!("../../assets/search.js");

pub const PLACEHOLDER_NAME: &str = "placeholder.svg";
pub const SHOTS_DIR: &str = "assets/shots";
pub const RUNTIME_HREF: &str = "assets/runtime.js";
pub const SW_HREF: &str = "assets/sw.js";
pub const SEARCH_HREF: &str = "assets/site.js";

pub fn write_static(out: &Path) -> Result<()> {
    let dir = out.join("assets");
    write_atomic(&dir.join("site.css"), CSS)?;
    write_atomic(&dir.join("logo.svg"), LOGO)?;
    write_atomic(&dir.join("favicon.svg"), FAVICON)?;
    write_atomic(&dir.join("placeholder.svg"), PLACEHOLDER)?;
    Ok(())
}

pub fn write_runtime(out: &Path) -> Result<()> {
    write_atomic(&out.join(RUNTIME_HREF), RUNTIME_JS)
}

/// Записать общий `assets/icons/ATTRIBUTION.txt` (theSVG + встроенные иконки).
pub fn write_attribution(out: &Path, text: &str) -> Result<()> {
    write_atomic(&out.join("assets/icons/ATTRIBUTION.txt"), text.as_bytes())
}

/// Сгенерированная монограмма для пакета без иконки (детерминированно).
pub fn write_monogram(out: &Path, package: &str) -> Result<PathBuf> {
    let letter = package
        .chars()
        .find(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('?');
    let color = monogram_color(package);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\">\
         <rect width=\"64\" height=\"64\" rx=\"14\" fill=\"{color}\"/>\
         <text x=\"32\" y=\"42\" text-anchor=\"middle\" \
         font-family=\"system-ui,-apple-system,Segoe UI,sans-serif\" \
         font-size=\"30\" font-weight=\"600\" fill=\"#fff\">{letter}</text></svg>"
    );
    let path = out
        .join("assets/icons")
        .join(format!("{}.svg", safe_file_name(package)));
    write_atomic(&path, svg.as_bytes())?;
    Ok(path)
}

fn monogram_color(name: &str) -> &'static str {
    const COLORS: [&str; 12] = [
        "#c2410c", "#0f766e", "#1d4ed8", "#7c3aed", "#be123c", "#15803d", "#a16207", "#0e7490",
        "#4f46e5", "#b91c1c", "#047857", "#9333ea",
    ];
    let mut hash: u64 = 1469598103934665603;
    for byte in name.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    COLORS[(hash % COLORS.len() as u64) as usize]
}

pub fn write_service_worker(out: &Path) -> Result<()> {
    write_atomic(&out.join(SW_HREF), SERVICE_WORKER_JS)
}

pub fn write_search(out: &Path) -> Result<()> {
    write_atomic(&out.join(SEARCH_HREF), SEARCH_JS)
}

/// Безопасное имя файла для per-package JSON (защита от path traversal).
pub fn safe_file_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("package");
    }
    out
}

/// Безопасное расширение иконки; всё неподдерживаемое превращается в `png`.
pub fn icon_extension(original: &str) -> &'static str {
    match original
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("svg") => "svg",
        Some("png") => "png",
        Some("jpg") | Some("jpeg") => "jpg",
        Some("webp") => "webp",
        _ => "png",
    }
}

pub fn write_icon(out: &Path, package: &str, original: &str, bytes: &[u8]) -> Result<PathBuf> {
    let name = format!("{package}.{}", icon_extension(original));
    let path = out.join("assets/icons").join(&name);
    write_atomic(&path, bytes)?;
    Ok(path)
}

/// Копировать скриншот пакета в `assets/shots/<name>/` с безопасным именем.
pub fn write_shot(out: &Path, pkg: &str, file: &str, bytes: &[u8]) -> Result<PathBuf> {
    let safe = safe_name(file);
    let path = out.join(SHOTS_DIR).join(pkg).join(&safe);
    write_atomic(&path, bytes)?;
    Ok(path)
}

/// Безопасный человекочитаемый URL скриншота относительно корня страницы.
pub fn shot_href(root_prefix: &str, pkg: &str, file: &str) -> String {
    format!("{root_prefix}{SHOTS_DIR}/{pkg}/{}", safe_name(file))
}

fn safe_name(file: &str) -> String {
    Path::new(file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| file.to_string())
}

pub fn format_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_are_whitelisted() {
        assert_eq!(icon_extension("icon.svg"), "svg");
        assert_eq!(icon_extension("ICON.PNG"), "png");
        assert_eq!(icon_extension("icon.exe"), "png");
        assert_eq!(icon_extension("noext"), "png");
    }

    #[test]
    fn sizes_are_human_readable() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1024), "1.0 KiB");
        assert_eq!(format_size(2 * 1024 * 1024), "2.0 MiB");
    }

    #[test]
    fn monogram_is_deterministic() {
        let dir = std::env::temp_dir().join(format!("appspec-mono-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = write_monogram(&dir, "ghidra").unwrap();
        let bytes_a = std::fs::read(&a).unwrap();
        let b = write_monogram(&dir, "ghidra").unwrap();
        let bytes_b = std::fs::read(&b).unwrap();
        assert_eq!(bytes_a, bytes_b);
        let text = String::from_utf8(bytes_a).unwrap();
        assert!(text.contains(">G</text>"));
        assert!(text.contains("<svg"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
