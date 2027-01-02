// src/templates.rs
//
// Порядок поиска шаблонов:
//   0.  $APPSPEC_TEMPLATE_PATH (colon-separated)
//   1.  template_dir из спека
//   2.  <workspace>/templates/         — только под cargo test / APPSPEC_DEV
//   3.  <exe_dir>/templates/
//   4.  <spec_dir>/templates/, <spec_dir>/
//   5.  $XDG_CONFIG_HOME/appspec/templates/
//   6.  $XDG_DATA_DIRS/appspec/templates/
//   7.  вкомпилированный include_str!  — fallback
#![allow(dead_code)]

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use minijinja::{context, Environment};

use crate::spec::{Runtime, Spec};

// ===========================================================================
// Встроенные шаблоны
// ===========================================================================

const TPL_DF_DEB: &str = include_str!("../templates/Dockerfile.deb.j2");
const TPL_DF_TAR: &str = include_str!("../templates/Dockerfile.tar.j2");
const TPL_DF_APT: &str = include_str!("../templates/Dockerfile.apt.j2");
const TPL_DF_GENERIC: &str = include_str!("../templates/Dockerfile.generic.j2");
const TPL_DF_RPM: &str = include_str!("../templates/Dockerfile.rpm.j2");
const TPL_DF_ALPINE: &str = include_str!("../templates/Dockerfile.alpine.j2");
const TPL_DF_ALPINE_SLIM: &str = include_str!("../templates/Dockerfile.alpine-slim.j2");
const TPL_DF_FULL: &str = include_str!("../templates/Dockerfile.full.j2");
const TPL_DF_FULL_XZ: &str = include_str!("../templates/Dockerfile.full-xz.j2");
const TPL_DF_STATIC: &str = include_str!("../templates/Dockerfile.static.j2");
const TPL_DF_SCRATCH: &str = include_str!("../templates/Dockerfile.scratch.j2");

const TPL_RUN_DEFAULT: &str = include_str!("../templates/run.sh.j2");
const TPL_RUN_CLI: &str = include_str!("../templates/run-cli.sh.j2");
const TPL_INSTALLED_LAUNCHER: &str = include_str!("../templates/launcher.sh.j2");
const TPL_DESKTOP: &str = include_str!("../templates/app.desktop.j2");
const TPL_DF_DEB_LDD: &str = include_str!("../templates/Dockerfile.deb-ldd.j2");
const TPL_DF_QT_STATIC: &str = include_str!("../templates/Dockerfile.qt-static.j2");
const TPL_DF_APPIMAGE: &str = include_str!("../templates/Dockerfile.appimage.j2");
const TPL_DF_APPIMAGE_LIGHT: &str = include_str!("../templates/Dockerfile.appimage-light.j2");
const TPL_DF_RPM_LDD: &str = include_str!("../templates/Dockerfile.rpm-ldd.j2");
const TPL_DF_ELECTRON: &str = include_str!("../templates/Dockerfile.electron.j2");

fn builtin_dockerfile(name: &str) -> Option<&'static str> {
    Some(match name {
        "deb" => TPL_DF_DEB,
        "tar" | "tgz" | "targz" => TPL_DF_TAR,
        "apt" => TPL_DF_APT,
        "generic" => TPL_DF_GENERIC,
        "rpm" => TPL_DF_RPM,
        "alpine" => TPL_DF_ALPINE,
        "alpine-slim" => TPL_DF_ALPINE_SLIM,
        "full" => TPL_DF_FULL,
        "full-xz" => TPL_DF_FULL_XZ,
        "static" => TPL_DF_STATIC,
        "scratch" => TPL_DF_SCRATCH,
        "deb-ldd" | "ldd" => TPL_DF_DEB_LDD,
        "qt-static" | "qt" => TPL_DF_QT_STATIC,
        "appimage" => TPL_DF_APPIMAGE,
        "appimage-light" | "appimage-slim" => TPL_DF_APPIMAGE_LIGHT,
        "rpm-ldd" => TPL_DF_RPM_LDD,
        "electron" | "electron-deb" => TPL_DF_ELECTRON,
        _ => return None,
    })
}

fn builtin_launcher(name: &str) -> Option<&'static str> {
    Some(match name {
        "default" | "run.sh" => TPL_RUN_DEFAULT,
        "cli" => TPL_RUN_CLI,
        _ => return None,
    })
}

// ===========================================================================
// Dev / build-dir detection
// ===========================================================================

pub fn is_dev_mode() -> bool {
    if std::env::var_os("APPSPEC_DEV").is_some() {
        return true;
    }
    std::env::current_exe()
        .ok()
        .map(|p| {
            let s = p.to_string_lossy();
            s.contains("/target/debug/deps/") || s.contains("/target/release/deps/")
        })
        .unwrap_or(false)
}

fn build_templates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("templates")
}

fn build_config_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("config")
}

// ===========================================================================
// XDG helpers
// ===========================================================================

pub fn xdg_config_home() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("XDG_CONFIG_HOME") {
        let p = PathBuf::from(v);
        if p.is_absolute() {
            return Some(p);
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))
}

pub fn xdg_data_home() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("XDG_DATA_HOME") {
        let p = PathBuf::from(v);
        if p.is_absolute() {
            return Some(p);
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
}

pub fn xdg_data_dirs() -> Vec<PathBuf> {
    if let Some(v) = std::env::var_os("XDG_DATA_DIRS") {
        let list: Vec<PathBuf> = std::env::split_paths(&v)
            .filter(|p| p.is_absolute())
            .collect();
        if !list.is_empty() {
            return list;
        }
    }
    vec![
        PathBuf::from("/usr/local/share"),
        PathBuf::from("/usr/share"),
    ]
}

fn dedup(dirs: &mut Vec<PathBuf>) {
    let mut seen = HashSet::new();
    dirs.retain(|d| seen.insert(d.clone()));
}

// ===========================================================================
// Search paths
// ===========================================================================

pub fn search_dirs(spec_dir: &Path, extra_top: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();

    if let Some(v) = std::env::var_os("APPSPEC_TEMPLATE_PATH") {
        for p in std::env::split_paths(&v) {
            if p.is_absolute() {
                dirs.push(p);
            }
        }
    }

    if let Some(top) = extra_top {
        dirs.push(top.to_path_buf());
    }

    if is_dev_mode() {
        let b = build_templates_dir();
        if b.is_dir() {
            dirs.push(b);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("templates"));
        }
    }

    dirs.push(spec_dir.join("templates"));
    dirs.push(spec_dir.to_path_buf());

    if let Some(cfg) = xdg_config_home() {
        dirs.push(cfg.join("appspec/templates"));
    }

    for data in xdg_data_dirs() {
        dirs.push(data.join("appspec/templates"));
    }

    dedup(&mut dirs);
    dirs
}

pub fn config_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();

    if let Some(v) = std::env::var_os("APPSPEC_CONFIG_PATH") {
        for p in std::env::split_paths(&v) {
            if p.is_absolute() {
                dirs.push(p);
            }
        }
    }

    if is_dev_mode() {
        let b = build_config_dir();
        if b.is_dir() {
            dirs.push(b);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("config"));
        }
    }

    if let Some(cfg) = xdg_config_home() {
        dirs.push(cfg.join("appspec"));
    }

    dirs.push(PathBuf::from("/etc/appspec"));

    for data in xdg_data_dirs() {
        dirs.push(data.join("appspec"));
    }

    dedup(&mut dirs);
    dirs
}

pub fn find_config(name: &str) -> Option<PathBuf> {
    for d in config_dirs() {
        let p = d.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn find_config_any(names: &[&str]) -> Option<PathBuf> {
    let dirs = config_dirs();
    for d in &dirs {
        for n in names {
            let p = d.join(n);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

// ===========================================================================
// minijinja Environment + фильтры
// ===========================================================================

fn env() -> &'static Environment<'static> {
    static ENV: OnceLock<Environment<'static>> = OnceLock::new();
    ENV.get_or_init(|| {
        let mut e = Environment::new();
        e.add_filter("sh_quote", |s: String| sh_quote(&s));
        e.add_filter("json_array", |v: Vec<String>| json_array(&v));
        e.add_filter("docker_env", |s: String| docker_env(&s));
        e
    })
}

pub fn sh_quote(s: &str) -> String {
    let safe = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_-.:=+@,".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

pub fn json_array(items: &[String]) -> String {
    let inner: Vec<String> = items
        .iter()
        .map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    format!("[{}]", inner.join(", "))
}

/// Экранирование значения для `ENV K=V` в Dockerfile.
pub fn docker_env(value: &str) -> String {
    let safe = !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '/' | '_' | '-' | '.' | ':' | '+' | '=' | '@' | ',')
        });

    if safe {
        return value.to_string();
    }

    let mut out = String::with_capacity(value.len() + 8);
    for c in value.chars() {
        match c {
            ' ' => out.push_str("\\ "),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '#' => out.push_str("\\#"),
            _ => out.push(c),
        }
    }
    out
}

// ===========================================================================
// SIF metadata (LABEL)
// ===========================================================================

/// Экранирование значения для `LABEL key = "value"`.
///
/// Docker выполняет подстановку `${VAR}`/`$VAR` в значениях LABEL,
/// поэтому `$` тоже экранируется. Переводы строк и табы заменяются
/// пробелами — метаданные должны быть однострочными. Полный исходный
/// текст `.appspec` доступен в `org.appspec.spec.content.base64`
/// со всей разметкой.
fn escape_label(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' | '\r' | '\t' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// Сформировать набор LABEL-метаданных для финального Dockerfile.
///
/// Три пространства имён:
///   * `org.appspec.*` — собственные метаданные + содержимое спека;
///   * `org.label-schema.*` — стандарт label-schema.org (backward compat);
///   * `org.opencontainers.image.*` — современный OCI image spec.
///
/// Извлечение:
///   apptainer inspect --json --labels image.sif | jq .
///   apptainer inspect --json --labels image.sif \
///     | jq -r '."org.appspec.spec.content.base64"' | base64 -d
pub fn build_labels(spec: &Spec, spec_path: &Path) -> BTreeMap<String, String> {
    let pkg = &spec.package;
    let mut m = BTreeMap::new();

    // --- генератор / формат спека ---
    m.insert(
        "org.appspec.generator".into(),
        format!("appspec {}", env!("CARGO_PKG_VERSION")),
    );
    m.insert("org.appspec.spec.format".into(), "1".into());

    // --- RPM-style поля ---
    m.insert("org.appspec.package.name".into(), pkg.name.clone());
    m.insert("org.appspec.package.version".into(), pkg.version.clone());
    m.insert("org.appspec.package.arch".into(), spec.build.arch.clone());
    if let Some(v) = &pkg.release {
        m.insert("org.appspec.package.release".into(), v.clone());
    }
    if let Some(v) = pkg.epoch {
        m.insert("org.appspec.package.epoch".into(), v.to_string());
    }
    if let Some(v) = &pkg.summary {
        m.insert("org.appspec.package.summary".into(), v.clone());
    }
    if let Some(v) = &pkg.description {
        // Однострочная версия; оригинал — в spec.content.base64.
        m.insert(
            "org.appspec.package.description".into(),
            v.replace(['\n', '\r'], " "),
        );
    }
    if let Some(v) = &pkg.license {
        m.insert("org.appspec.package.license".into(), v.clone());
    }
    if let Some(v) = &pkg.url {
        m.insert("org.appspec.package.url".into(), v.clone());
    }
    if let Some(v) = &pkg.vendor {
        m.insert("org.appspec.package.vendor".into(), v.clone());
    }
    if let Some(v) = &pkg.packager {
        m.insert("org.appspec.package.packager".into(), v.clone());
    }

    // --- label-schema.org (backward compat) ---
    m.insert("org.label-schema.schema-version".into(), "1.0".into());
    m.insert("org.label-schema.name".into(), pkg.name.clone());
    m.insert("org.label-schema.version".into(), pkg.version.clone());
    if let Some(v) = pkg.summary.as_ref().or(pkg.description.as_ref()) {
        m.insert(
            "org.label-schema.description".into(),
            v.replace(['\n', '\r'], " "),
        );
    }
    if let Some(v) = &pkg.license {
        m.insert("org.label-schema.license".into(), v.clone());
    }
    if let Some(v) = &pkg.url {
        m.insert("org.label-schema.url".into(), v.clone());
    }
    if let Some(v) = &pkg.vendor {
        m.insert("org.label-schema.vendor".into(), v.clone());
    }

    // --- OCI image spec (современный стандарт) ---
    m.insert("org.opencontainers.image.title".into(), pkg.name.clone());
    m.insert(
        "org.opencontainers.image.version".into(),
        pkg.version.clone(),
    );
    if let Some(v) = pkg.summary.as_ref().or(pkg.description.as_ref()) {
        m.insert(
            "org.opencontainers.image.description".into(),
            v.replace(['\n', '\r'], " "),
        );
    }
    if let Some(v) = &pkg.license {
        m.insert("org.opencontainers.image.licenses".into(), v.clone());
    }
    if let Some(v) = &pkg.url {
        m.insert("org.opencontainers.image.url".into(), v.clone());
    }
    if let Some(v) = &pkg.vendor {
        m.insert("org.opencontainers.image.vendor".into(), v.clone());
    }

    // --- [dependencies] (§8.3) ---
    // Значения — JSON-массивы строк. Пустые массивы не пишутся,
    // чтобы старые SIF без [dependencies] оставались обратносовместимыми
    // (repo add заполняет meta.json пустыми массивами).
    let json_array = |v: &[String]| -> Option<String> {
        if v.is_empty() {
            None
        } else {
            serde_json::to_string(v).ok()
        }
    };
    if let Some(s) = json_array(&spec.dependencies.requires) {
        m.insert("org.appspec.dependencies.requires".into(), s);
    }
    if let Some(s) = json_array(&spec.dependencies.provides) {
        m.insert("org.appspec.dependencies.provides".into(), s);
    }
    if let Some(s) = json_array(&spec.dependencies.conflicts) {
        m.insert("org.appspec.dependencies.conflicts".into(), s);
    }

    // --- [build].base_digest (§8.2) ---
    if let Some(d) = &spec.build.base_digest {
        m.insert("org.appspec.build.base.digest".into(), d.clone());
    }

    // --- содержимое спека для восстановления ---

    // --- иконка (E-icon): base64 в SIF для install-from-repo ---
    let wants_icon = spec.install.desktop.unwrap_or(false) || spec.install.icon.is_some();
    let mut icon_data: Option<(Vec<u8>, String)> = None;
    if let Some(icon_rel) = &spec.install.icon {
        let icon_path = spec_path
            .parent()
            .map(|p| p.join(icon_rel))
            .unwrap_or_else(|| PathBuf::from(icon_rel));
        match std::fs::read(&icon_path) {
            Ok(raw) => {
                let filename = icon_path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("{}.png", pkg.name));
                icon_data = Some((raw, filename));
            }
            Err(e) => {
                let hint = if spec.install.icon_fallback.unwrap_or(true) && crate::icons::enabled()
                {
                    "попробую theSVG"
                } else {
                    "иконки не будет"
                };
                crate::log(format!(
                    "warning: не могу прочитать иконку {}: {} ({})",
                    icon_path.display(),
                    e,
                    hint
                ));
            }
        }
    }
    if icon_data.is_none() && wants_icon && spec.install.icon_fallback.unwrap_or(true) {
        let mut names: Vec<&str> = vec![pkg.name.as_str()];
        if let Some(b) = &pkg.bin {
            if !b.is_empty() {
                names.push(b.as_str());
            }
        }
        icon_data = crate::icons::fetch_svg(&names);
    }
    if let Some((raw, filename)) = icon_data {
        if raw.len() > 4 * 1024 * 1024 {
            crate::log(format!(
                "warning: иконка {} слишком большая ({} B); LABEL может не пролезть в SIF",
                filename,
                raw.len()
            ));
        }
        let mime = guess_icon_mimetype(&filename, &raw);
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(&raw);
        let sha = format!("{:x}", h.finalize());
        m.insert("org.appspec.icon.filename".into(), filename);
        m.insert("org.appspec.icon.mimetype".into(), mime.to_string());
        m.insert("org.appspec.icon.sha256".into(), sha);
        m.insert("org.appspec.icon.size".into(), raw.len().to_string());
        m.insert(
            "org.appspec.icon.content.base64".into(),
            base64::engine::general_purpose::STANDARD.encode(&raw),
        );
    }
    match std::fs::read(spec_path) {
        Ok(raw) => {
            let filename = spec_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            m.insert("org.appspec.spec.filename".into(), filename);
            m.insert("org.appspec.spec.size".into(), raw.len().to_string());

            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            hasher.update(&raw);
            m.insert(
                "org.appspec.spec.sha256".into(),
                format!("{:x}", hasher.finalize()),
            );

            m.insert(
                "org.appspec.spec.content.base64".into(),
                base64::engine::general_purpose::STANDARD.encode(&raw),
            );
        }
        Err(e) => {
            crate::log(format!(
                "warning: не могу прочитать {} для метаданных: {}",
                spec_path.display(),
                e
            ));
        }
    }

    m
}

fn render_label_block(labels: &BTreeMap<String, String>) -> String {
    let mut s = String::with_capacity(1024);
    s.push_str("# --- appspec metadata (LABEL) ---\n");
    for (k, v) in labels {
        // Современный синтаксис `LABEL key="value"`.
        // Пробелы вокруг `=` НЕДОПУСТИМЫ: Docker/buildah парсит такую строку
        // как legacy `LABEL key value`, и `= "value"` целиком становится
        // значением лейбла (отсюда префикс "= " в `apptainer inspect`).
        s.push_str(&format!("LABEL {}=\"{}\"\n", k, escape_label(v)));
    }
    s
}

/// Найти позицию последней инструкции `FROM `, начинающейся с начала
/// строки. Возвращает байтовое смещение.
fn find_last_from(df: &str) -> Option<usize> {
    let mut pos = 0usize;
    let mut last: Option<usize> = None;
    for line in df.split_inclusive('\n') {
        if line.starts_with("FROM ") {
            last = Some(pos);
        }
        pos += line.len();
    }
    last
}

/// Вставить блок LABEL сразу после последней `FROM ` (то есть в
/// начало финальной стадии). Если `FROM` не найдено — предупреждение,
/// Dockerfile остаётся без изменений.
fn inject_labels(mut df: String, labels: &BTreeMap<String, String>) -> String {
    let block = render_label_block(labels);

    let Some(pos) = find_last_from(&df) else {
        crate::log("warning: в Dockerfile нет инструкции `FROM` — метаданные не добавлены");
        return df;
    };

    // Смещение сразу после символа '\n', завершающего строку FROM.
    let after = pos
        + df[pos..]
            .find('\n')
            .map(|i| i + 1)
            .unwrap_or_else(|| df.len() - pos);

    df.insert_str(after, &block);
    df
}

// ===========================================================================
// Резолвинг и рендер
// ===========================================================================

fn load_template(
    explicit_file: Option<&Path>,
    extra_dir: Option<&Path>,
    spec_dir: &Path,
    name: &str,
    builtin: Option<&'static str>,
    variants: &[String],
) -> Result<(String, String)> {
    let dirs = search_dirs(spec_dir, extra_dir);

    if let Some(tf) = explicit_file {
        if tf.is_absolute() {
            if tf.is_file() {
                let src = std::fs::read_to_string(tf)
                    .with_context(|| format!("reading {}", tf.display()))?;
                return Ok((src, tf.display().to_string()));
            }
            bail!("template_file не найден: {}", tf.display());
        }
        for d in &dirs {
            let cand = d.join(tf);
            if cand.is_file() {
                let src = std::fs::read_to_string(&cand)
                    .with_context(|| format!("reading {}", cand.display()))?;
                return Ok((src, cand.display().to_string()));
            }
        }
        bail!(
            "template_file `{}` не найден.\n  искал в: {:#?}",
            tf.display(),
            dirs
        );
    }

    for d in &dirs {
        for v in variants {
            let cand = d.join(v);
            if cand.is_file() {
                let src = std::fs::read_to_string(&cand)
                    .with_context(|| format!("reading {}", cand.display()))?;
                return Ok((src, cand.display().to_string()));
            }
        }
    }

    if let Some(src) = builtin {
        return Ok((src.to_string(), format!("<builtin:{name}>")));
    }

    bail!(
        "шаблон `{}` не найден.\n  искал варианты: {:#?}\n  в каталогах: {:#?}",
        name,
        variants,
        dirs
    )
}

fn render(source: &str, origin: &str, ctx: minijinja::Value) -> Result<String> {
    env()
        .template_from_str(source)
        .map_err(|e| anyhow!("template parse error in {origin}: {e}"))?
        .render(ctx)
        .map_err(|e| anyhow!("template render error in {origin}: {e}"))
}

fn substitute(t: &str, spec: &Spec) -> String {
    t.replace("{name}", &spec.package.name)
        .replace("{version}", &spec.package.version)
        .replace("{arch}", &spec.build.arch)
}

fn heredoc_tag(spec: &Spec) -> String {
    // Deterministic on purpose: `appspec run` re-renders the launcher and
    // writes only when content changes. A time/random tag would make every
    // run look different and rewrite the file (and defeat mtime checks).
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(spec.package.name.as_bytes());
    h.update(b"\0");
    h.update(spec.package.version.as_bytes());
    h.update(b"\0");
    if let Some(s) = &spec.runtime.setup {
        h.update(s.as_bytes());
    }
    h.update(b"\0");
    if let Some(e) = &spec.runtime.entry {
        h.update(e.as_bytes());
    }
    let digest = format!("{:x}", h.finalize());
    format!("APPSPEC_SETUP_{}", &digest[..16])
}

// ===========================================================================
// Построение shell-строк для bind'ов
// ===========================================================================

pub(crate) fn build_bind_lines(rt: &Runtime) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();

    for b in &rt.binds {
        if let Some(forced) = b.strip_prefix('!') {
            lines.push(format!(r#"BINDS="$BINDS --bind {forced}""#));
        } else {
            let src = b.split(':').next().unwrap_or(b.as_str());
            lines.push(format!(
                r#"[ -e "{src}" ] && BINDS="$BINDS --bind {b}" || true"#
            ));
        }
    }

    for b in &rt.optional_binds {
        let b_clean = b.strip_prefix('!').unwrap_or(b);
        let src = b_clean.split(':').next().unwrap_or(b_clean);
        lines.push(format!(
            r#"[ -e "{src}" ] && BINDS="$BINDS --bind {b_clean}" || true"#
        ));
    }

    lines
}

// ===========================================================================
// Dockerfile
// ===========================================================================

pub fn render_dockerfile(spec: &Spec, spec_dir: &Path, spec_path: &Path) -> Result<String> {
    let b = &spec.build;

    let name = b
        .template
        .clone()
        .unwrap_or_else(|| b.source.kind.clone().unwrap_or_else(|| "generic".into()));
    let builtin = builtin_dockerfile(&name);
    let variants = vec![format!("{name}.j2"), format!("Dockerfile.{name}.j2")];

    let (source, origin) = load_template(
        b.template_file.as_deref(),
        b.template_dir.as_deref(),
        spec_dir,
        &name,
        builtin,
        &variants,
    )?;

    let binary = b
        .collect
        .binary
        .clone()
        .unwrap_or_else(|| format!("/usr/bin/{}", spec.package.name));
    let cmd = b
        .scratch
        .cmd
        .clone()
        .unwrap_or_else(|| vec![binary.clone()]);
    let workdir = b.scratch.workdir.clone().unwrap_or_else(|| "/".into());

    let magicpak_version = b
        .collect
        .magicpak_version
        .clone()
        .unwrap_or_else(|| "v1.4.0".into());
    let busybox_url = b.collect.busybox_url.clone().unwrap_or_else(|| {
        "https://busybox.net/downloads/binaries/1.35.0-x86_64-linux-musl/busybox".into()
    });

    let collect_timeout = b
        .collect
        .timeout_secs
        .map(|n| n.to_string())
        .unwrap_or_else(|| "30".into());

    let rendered = render(
        &source,
        &origin,
        context! {
            pkg              => &spec.package,
            build            => &spec.build,
            runtime          => &spec.runtime,
            source_url       => substitute(&b.source.url, spec),
            binary           => binary,
            cmd              => cmd,
            workdir          => workdir,
            magicpak_version => magicpak_version,
            busybox_url      => busybox_url,
            collect_timeout  => collect_timeout,
        },
    )?;

    let labels = build_labels(spec, spec_path);
    Ok(inject_labels(rendered, &labels))
}

// ===========================================================================
// Launcher (`appspec run`)
// ===========================================================================

pub fn render_launcher(spec: &Spec, spec_dir: &Path) -> Result<String> {
    render_launcher_impl(spec, spec_dir, None)
}

pub fn render_launcher_abs(spec: &Spec, sif_abs: &Path) -> Result<String> {
    render_launcher_impl(spec, Path::new("."), Some(sif_abs))
}

fn render_launcher_impl(spec: &Spec, spec_dir: &Path, sif_abs: Option<&Path>) -> Result<String> {
    let rt = &spec.runtime;

    let default_name = match rt.mode.as_deref() {
        Some("cli") => "cli",
        _ => "default",
    };
    let name = rt.template.clone().unwrap_or_else(|| default_name.into());
    let builtin = builtin_launcher(&name);

    let variants = if name == "cli" {
        vec![
            "run-cli.sh.j2".to_string(),
            "cli.j2".to_string(),
            format!("run.{}.cli.j2", spec.package.name),
        ]
    } else {
        vec![
            format!("{name}.j2"),
            format!("run.{name}.sh.j2"),
            format!("run.{}.sh.j2", spec.package.name),
        ]
    };

    let (source, origin) = load_template(
        rt.template_file.as_deref(),
        rt.template_dir.as_deref(),
        spec_dir,
        &name,
        builtin,
        &variants,
    )?;

    let env_passthrough: Vec<String> = rt
        .env_passthrough
        .clone()
        .unwrap_or_else(|| vec!["DISPLAY".into()]);

    let env_checks: Vec<String> = env_passthrough
        .iter()
        .map(|v| format!(r#"[ -n "${{{v}:-}}" ] && X_ENV="$X_ENV --env {v}=${{{v}}}" || true"#))
        .collect();

    let bind_lines = build_bind_lines(rt);
    let create_dirs: Vec<String> = rt.create_dirs.clone();

    let setup = rt.setup.as_deref().map(str::trim_end).map(str::to_string);
    let entry = rt.entry.as_deref().map(str::trim_end).map(str::to_string);

    let sif_file_val: String = match sif_abs {
        Some(p) => p.display().to_string(),
        None => spec.sif_file(),
    };
    let sif_is_absolute = sif_abs.is_some() || sif_file_val.starts_with('/');

    render(
        &source,
        &origin,
        context! {
            pkg             => &spec.package,
            runtime         => &spec.runtime,
            sif_file        => sif_file_val,
            sif_is_absolute => sif_is_absolute,
            image_name      => spec.image_name(),
            bind_lines      => bind_lines,
            env_checks      => env_checks,
            create_dirs     => create_dirs,
            xauthority_auto => rt.xauthority_auto.unwrap_or(true),
            pulse_auto      => rt.pulse_auto.unwrap_or(true),
            heredoc_tag     => heredoc_tag(spec),
            runtime_setup   => setup,
            runtime_entry   => entry,
            workdir         => rt.workdir.clone().unwrap_or_else(|| "/config/home".into()),
            persist => rt.persist.unwrap_or(false),
            instance_base => spec.package.name.clone(),
        },
    )
}

// ===========================================================================
// Launcher для `appspec install`
// ===========================================================================

pub fn render_installed_launcher(
    spec: &Spec,
    sif_path: &Path,
    setup_path: &Path,
    state_dir: &Path,
    scope: crate::install::Scope,
) -> Result<String> {
    let rt = &spec.runtime;

    let variants = vec!["launcher.j2".to_string(), "launcher.sh.j2".to_string()];
    let (source, origin) = load_template(
        None,
        None,
        Path::new("."),
        "launcher",
        Some(TPL_INSTALLED_LAUNCHER),
        &variants,
    )?;

    let bind_lines = build_bind_lines(rt);
    let create_dirs: Vec<String> = rt.create_dirs.clone();

    render(
        &source,
        &origin,
        context! {
            pkg         => &spec.package,
            runtime     => &spec.runtime,
            install     => &spec.install,
            scope       => scope.as_str(),
            sif_path    => sif_path.display().to_string(),
            setup_path  => setup_path.display().to_string(),
            state_dir   => state_dir.display().to_string(),
            bind_lines  => bind_lines,
            create_dirs => create_dirs,
        },
    )
}

// ===========================================================================
// .desktop
// ===========================================================================

pub fn render_desktop(
    spec: &Spec,
    launcher_path: &Path,
    scope: crate::install::Scope,
) -> Result<String> {
    render(
        TPL_DESKTOP,
        "<builtin:app.desktop>",
        context! {
            pkg           => &spec.package,
            install       => &spec.install,
            scope         => scope.as_str(),
            launcher_path => launcher_path.display().to_string(),
        },
    )
}

// ===========================================================================
// Regression (0.4.6): `appspec install` must emit `[runtime.vars]`.
// ===========================================================================
// Symptom (0.4.5): installed launcher failed with `unbound variable` on
// `$MUSIC_DIR` / `$CONFIG_DIR` because `templates/launcher.sh.j2` did not
// render `runtime.vars` (unlike `run.sh.j2`).
/// Угадать MIME-тип иконки по имени файла и magic bytes.
fn guess_icon_mimetype(filename: &str, bytes: &[u8]) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".svg") || bytes.starts_with(b"<?xml") || bytes.starts_with(b"<svg") {
        return "image/svg+xml";
    }
    if lower.ends_with(".png") || bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return "image/png";
    }
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") || bytes.starts_with(&[0xff, 0xd8, 0xff])
    {
        return "image/jpeg";
    }
    "application/octet-stream"
}

#[cfg(test)]
mod installed_launcher_tests {
    use super::*;
    use crate::install::Scope;
    use std::path::Path;

    #[test]
    fn installed_launcher_emits_runtime_vars() {
        let tmp = tempfile::TempDir::new().unwrap();
        let spec_path = tmp.path().join("demo.appspec");
        std::fs::write(
            &spec_path,
            r#"
[package]
name    = "demo"
version = "0.0.1"

[build]
base     = "alpine:3.21"
template = "alpine"

[runtime]
sif_file = "demo.sif"
binds    = ["$CONFIG_DIR/home:/config/home", "$MUSIC_DIR:/music:ro"]

[runtime.vars]
CONFIG_DIR = "$HOME/demo_config"
MUSIC_DIR  = "${MUSIC_DIR:-$HOME/Music}"
"#,
        )
        .unwrap();
        let spec = crate::load_spec(&spec_path).expect("load_spec");
        let out = render_installed_launcher(
            &spec,
            Path::new("/srv/demo.sif"),
            Path::new("/srv/setup.sh"),
            Path::new("/srv/state"),
            Scope::User,
        )
        .expect("render_installed_launcher");

        assert!(
            out.contains(r#"CONFIG_DIR="$HOME/demo_config""#),
            "CONFIG_DIR from [runtime.vars] missing:\n{out}"
        );
        assert!(
            out.contains(r#"MUSIC_DIR="${MUSIC_DIR:-$HOME/Music}""#),
            "MUSIC_DIR from [runtime.vars] missing:\n{out}"
        );
        assert!(
            out.contains(r#"CONFIG_DIR="$STATE""#),
            "CONFIG_DIR override missing:\n{out}"
        );

        let vars_pos = out.find("MUSIC_DIR=").expect("MUSIC_DIR assignment");
        let bind_pos = out.find("--bind").expect("first --bind");
        assert!(
            vars_pos < bind_pos,
            "runtime.vars must precede bind_lines (vars={vars_pos}, bind={bind_pos}):\n{out}"
        );
    }

    #[test]
    fn installed_launcher_without_runtime_vars_still_renders() {
        let tmp = tempfile::TempDir::new().unwrap();
        let spec_path = tmp.path().join("demo.appspec");
        std::fs::write(
            &spec_path,
            r#"
[package]
name    = "demo"
version = "0.0.1"

[build]
base     = "alpine:3.21"
template = "alpine"

[runtime]
sif_file = "demo.sif"
"#,
        )
        .unwrap();
        let spec = crate::load_spec(&spec_path).expect("load_spec");
        let out = render_installed_launcher(
            &spec,
            Path::new("/srv/demo.sif"),
            Path::new("/srv/setup.sh"),
            Path::new("/srv/state"),
            Scope::User,
        )
        .expect("render_installed_launcher");

        assert!(
            out.contains(r#"CONFIG_DIR="$STATE""#),
            "CONFIG_DIR override missing:\n{out}"
        );
        assert!(
            !out.contains("user variables from [runtime.vars]"),
            "no [runtime.vars] block expected when [runtime.vars] is absent:\n{out}"
        );
    }

    #[test]
    fn new_builtin_templates_render() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cases = [
            (
                "full-xz",
                "type = \"tar\"\nurl = \"https://example.invalid/a.tar.xz\"",
                "binary = \"/opt/a/a\"",
                "tar -xf",
            ),
            (
                "appimage-light",
                "type = \"appimage\"\nurl = \"https://example.invalid/a.AppImage\"",
                "binary = \"shared/bin/ladybird\"",
                "Адресный проход",
            ),
        ];
        for (tpl, source, collect, expected) in cases {
            let spec_path = tmp.path().join(format!("{tpl}.appspec"));
            std::fs::write(
                &spec_path,
                format!(
                    r#"
[package]
name    = "demo-{tpl}"
version = "0.0.1"

[build]
base     = "debian:bookworm"
template = "{tpl}"

[build.source]
{source}

[build.collect]
{collect}

[build.scratch]
cmd = ["/opt/demo"]

[runtime]
sif_file = "demo.sif"
"#
                ),
            )
            .unwrap();
            let spec = crate::load_spec(&spec_path).expect("load_spec");
            let out = render_dockerfile(&spec, tmp.path(), &spec_path).expect("render");
            assert!(out.contains("FROM scratch"), "{tpl}:\n{out}");
            assert!(out.contains(expected), "{tpl} missing `{expected}`:\n{out}");
        }
    }

    #[test]
    fn static_template_copies_local_source_tar() {
        let tmp = tempfile::TempDir::new().unwrap();
        let spec_path = tmp.path().join("demo.appspec");
        std::fs::write(
            &spec_path,
            r#"
[package]
name    = "demo"
version = "0.0.1"

[build]
base     = "alpine:3.21"
template = "static"

[build.source]
type             = "tar"
url              = "demo-0.0.1-linux-musl-x86_64.tar.gz"
extract_to       = "/usr/local/bin"
strip_components = 1

[build.collect]
binary = "/usr/local/bin/demo"

[build.scratch]
cmd = ["/usr/local/bin/demo", "--version"]

[runtime]
sif_file = "demo.sif"
"#,
        )
        .unwrap();
        let spec = crate::load_spec(&spec_path).expect("load_spec");
        let out = render_dockerfile(&spec, tmp.path(), &spec_path).expect("render");
        assert!(
            out.contains("COPY demo-0.0.1-linux-musl-x86_64.tar.gz /tmp/pkg.tar.gz"),
            "local source must be COPYed:\n{out}"
        );
        assert!(
            !out.contains("ARG SRC_URL"),
            "local source must not use wget:\n{out}"
        );
    }

    #[test]
    fn full_template_copies_local_source_tar() {
        let tmp = tempfile::TempDir::new().unwrap();
        let spec_path = tmp.path().join("demo-desktop.appspec");
        std::fs::write(
            &spec_path,
            r#"
[package]
name    = "demo-desktop"
version = "0.0.1"

[build]
base     = "debian:bookworm"
template = "full"
tools    = ["ca-certificates", "wget", "tar"]

[build.source]
type             = "tar"
url              = "demo-desktop-0.0.1-linux-x86_64.tar.gz"
extract_to       = "/opt/demo-desktop"
strip_components = 1

[build.apt]
extra = ["libgl1"]

[runtime]
sif_file = "demo-desktop.sif"
"#,
        )
        .unwrap();
        let spec = crate::load_spec(&spec_path).expect("load_spec");
        let out = render_dockerfile(&spec, tmp.path(), &spec_path).expect("render");
        assert!(
            out.contains("COPY demo-desktop-0.0.1-linux-x86_64.tar.gz /tmp/pkg.tar.gz"),
            "full template must COPY local source:\n{out}"
        );
        assert!(
            !out.contains("ARG SRC_URL"),
            "local source must not use wget:\n{out}"
        );
        assert!(
            out.contains("FROM scratch"),
            "full template final stage:\n{out}"
        );
    }

    #[test]
    fn launcher_heredoc_tag_is_deterministic() {
        let tmp = tempfile::TempDir::new().unwrap();
        let spec_path = tmp.path().join("demo.appspec");
        std::fs::write(
            &spec_path,
            r#"
[package]
name    = "demo"
version = "0.0.1"

[build]
base     = "alpine:3.21"
template = "alpine"

[runtime]
sif_file = "demo.sif"
entry    = "exec echo hi"
"#,
        )
        .unwrap();
        let spec = crate::load_spec(&spec_path).expect("load_spec");
        let a = render_launcher(&spec, tmp.path()).expect("launcher");
        let b = render_launcher(&spec, tmp.path()).expect("launcher");
        assert_eq!(a, b, "launcher rendering must be stable");
        let tag = a
            .lines()
            .find_map(|l| l.split("<<'").nth(1))
            .and_then(|s| s.strip_suffix('\''))
            .expect("heredoc tag");
        assert!(tag.starts_with("APPSPEC_SETUP_"), "tag: {tag}");
    }
}
