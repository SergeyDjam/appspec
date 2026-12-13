//! Словари интерфейса `en`/`ru` (LC-2). Плоские ключи вида `nav.catalog`.

use anyhow::{Context, Result};
use std::collections::BTreeMap;

use super::config::Config;
use super::source::Source;

const EN: &str = include_str!("../../i18n/en.toml");
const RU: &str = include_str!("../../i18n/ru.toml");

pub fn strings(lang: &str) -> Result<BTreeMap<String, String>> {
    let mut out = flatten(parse(EN, "en")?);
    if lang != "en" {
        let text = match lang {
            "ru" => RU,
            _ => EN, // fallback на primary (LC-3/LC-2)
        };
        for (k, v) in flatten(parse(text, lang)?) {
            out.insert(k, v);
        }
    }
    Ok(out)
}

/// Локализованный overlay пакета: `catalog/<name>/i18n/<lang>.toml`
/// (LC-3, CT-7). Возвращает `None`, если overlay отсутствует.
pub fn package_overlay(
    source: &Source,
    cfg: &Config,
    pkg_name: &str,
    lang: &str,
) -> Result<Option<BTreeMap<String, String>>> {
    if lang == "en" || lang.is_empty() {
        return Ok(None);
    }
    let Some(bytes) = source.read_catalog_file(cfg, pkg_name, &format!("i18n/{lang}.toml"))? else {
        return Ok(None);
    };
    let text = String::from_utf8(bytes).context("i18n overlay is not UTF-8")?;
    let value: toml::Value = toml::from_str(&text).context("parsing i18n overlay")?;
    Ok(Some(flatten(value)))
}

fn parse(text: &str, lang: &str) -> Result<toml::Value> {
    toml::from_str(text).with_context(|| format!("parsing i18n/{lang}.toml"))
}

fn flatten(value: toml::Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    walk("", &value, &mut out);
    out
}

fn walk(prefix: &str, value: &toml::Value, out: &mut BTreeMap<String, String>) {
    match value {
        toml::Value::Table(table) => {
            for (k, v) in table {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                walk(&key, v, out);
            }
        }
        toml::Value::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        other => {
            out.insert(prefix.to_string(), other.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_locales_loaded() {
        let en = strings("en").unwrap();
        let ru = strings("ru").unwrap();
        assert_eq!(en.get("nav.catalog").unwrap(), "Catalog");
        assert_eq!(ru.get("nav.catalog").unwrap(), "Каталог");
        assert_eq!(ru.get("action.start").unwrap(), "Старт");
        assert_eq!(en.get("action.start").unwrap(), "Start");
        assert_eq!(en.keys().count(), ru.keys().count());
    }

    #[test]
    fn unknown_language_falls_back() {
        let de = strings("de").unwrap();
        assert_eq!(de.get("nav.catalog").unwrap(), "Catalog");
    }
}
