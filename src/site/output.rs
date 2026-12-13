//! Атомарная запись и сравнение файлов для `--check`.

use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp-{}",
        path.extension().and_then(|x| x.to_str()).unwrap_or(""),
        std::process::id()
    ));
    {
        let mut f =
            fs::File::create(&tmp).with_context(|| format!("creating {}", tmp.display()))?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
        .with_context(|| format!("renaming {} → {}", tmp.display(), path.display()))?;
    Ok(())
}

/// `true`, если файл существует и байт-в-байт совпадает с ожидаемым.
pub fn matches(path: &Path, bytes: &[u8]) -> Result<bool> {
    match fs::read(path) {
        Ok(actual) => Ok(actual == bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

/// Список всех файлов в дереве (рекурсивно).
pub fn collect_files(root: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if root.is_file() {
        out.push(root.to_path_buf());
        return Ok(());
    }
    for entry in fs::read_dir(root).with_context(|| format!("listing {}", root.display()))? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// Отличающиеся относительные пути между двумя деревьями (a — эталон, b — факт).
pub fn diff_files(a: &Path, b: &Path) -> Result<Vec<String>> {
    let mut left = Vec::new();
    collect_files(a, &mut left)?;
    let mut right = Vec::new();
    collect_files(b, &mut right)?;

    let mut names: BTreeSet<String> = BTreeSet::new();
    for path in &left {
        let rel = path
            .strip_prefix(a)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        names.insert(rel.clone());
        let other = b.join(&rel);
        if !other.is_file() || fs::read(path)? != fs::read(&other)? {
            return Ok(vec![rel]);
        }
    }
    let mut drift = Vec::new();
    for path in &right {
        let rel = path
            .strip_prefix(b)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        if !names.contains(&rel) {
            drift.push(rel);
        }
    }
    Ok(drift)
}

/// Удалить все файлы в дереве (используется `--clean` внутри `--out`).
pub fn clean(root: &Path) -> Result<()> {
    if root.is_file() {
        fs::remove_file(root)?;
        return Ok(());
    }
    for entry in fs::read_dir(root).with_context(|| format!("listing {}", root.display()))? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            clean(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}
