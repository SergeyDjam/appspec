//! Рендеринг страниц: minijinja + autoescape, Markdown, локали en/ru.
//!
//! Модуль не зависит от standalone-обёртки и после слияния переносится
//! в `appspec/src/site/render.rs` без изменений.

use anyhow::{Context, Result};
use minijinja::{AutoEscape, Environment, Value};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

use super::assets;
use super::config::Config;
use super::i18n;
use super::markdown;
use super::model::{CatalogModel, SitePackage, VersionView};
use super::nav;
use super::output::write_atomic;
use super::source::Source;

type PageContext = BTreeMap<&'static str, Value>;

const BASE: &str = include_str!("../../templates/site/base.html.j2");
const MACROS: &str = include_str!("../../templates/site/macros.html.j2");
const INDEX: &str = include_str!("../../templates/site/index.html.j2");
const PACKAGE: &str = include_str!("../../templates/site/package.html.j2");
const LIST: &str = include_str!("../../templates/site/list.html.j2");
const NOT_FOUND: &str = include_str!("../../templates/site/404.html.j2");

pub fn render(cfg: &Config, model: &CatalogModel, source: &Source, out: &Path) -> Result<usize> {
    assets::write_static(out)?;
    if cfg.search {
        assets::write_search(out)?;
        write_search_json(model, out)?;
    }
    if cfg.runtime_enabled {
        assets::write_runtime(out)?;
        if cfg.service_worker {
            assets::write_service_worker(out)?;
        }
    }
    let icons = copy_icons(model, source, cfg, out)?;
    copy_shots(model, source, cfg, out)?;
    write_package_meta(model, out)?;
    write_sitemap(cfg, model, out)?;
    write_robots(cfg, out)?;
    if cfg.feeds {
        super::feed::write(cfg, model, out)?;
    }
    write_nojekyll(out)?;
    let env = build_env()?;
    let mut pages = 0usize;

    for (index, lang) in cfg.languages.iter().enumerate() {
        let primary = index == 0;
        let locale_prefix = if primary {
            String::new()
        } else {
            format!("{lang}/")
        };
        let strings = i18n::strings(lang)?;

        // --- index ---------------------------------------------------------
        let logical = "";
        let root_prefix = root_prefix_for(&format!("{locale_prefix}{logical}"));
        let link_prefix = format!("{root_prefix}{locale_prefix}");
        let mut ctx = base_ctx(
            cfg,
            model,
            lang,
            &locale_prefix,
            logical,
            &strings,
            &root_prefix,
            &cfg.title,
            &cfg.description,
        )?;
        let cards = build_cards(cfg, model, &icons, &root_prefix, &link_prefix);
        let mut sorted: Vec<&SitePackage> = model.packages.iter().collect();
        nav::sort_packages(&mut sorted);
        let page_slices = nav::paginate(&sorted, cfg.page_size);
        let all_cards: Vec<Value> = sorted
            .iter()
            .take(3)
            .filter_map(|pkg| cards.get(&pkg.name).cloned())
            .collect();
        let latest_built = |pkg: &&SitePackage| {
            pkg.versions
                .last()
                .map(|v| v.built_at.clone())
                .unwrap_or_default()
        };
        let mut new_refs: Vec<&SitePackage> = model
            .packages
            .iter()
            .filter(|p| p.versions.len() <= 1)
            .collect();
        let mut updated_refs: Vec<&SitePackage> = model
            .packages
            .iter()
            .filter(|p| p.versions.len() > 1)
            .collect();
        new_refs.sort_by_key(|p| std::cmp::Reverse(latest_built(p)));
        updated_refs.sort_by_key(|p| std::cmp::Reverse(latest_built(p)));
        let new_cards: Vec<Value> = new_refs
            .iter()
            .take(3)
            .filter_map(|pkg| cards.get(&pkg.name).cloned())
            .collect();
        let updated_cards: Vec<Value> = updated_refs
            .iter()
            .take(3)
            .filter_map(|pkg| cards.get(&pkg.name).cloned())
            .collect();
        let new_count = new_refs.len();
        let updated_count = updated_refs.len();

        let grouped = nav::categories(model);
        let category_links: Vec<serde_json::Value> = grouped
            .iter()
            .map(|(slug, list)| {
                json!({
                    "slug": slug,
                    "label": group_label(&strings, slug),
                    "href": format!("{link_prefix}c/{slug}/"),
                    "count": list.len(),
                })
            })
            .collect();
        let letter_links: Vec<serde_json::Value> = nav::letter_index(model)
            .iter()
            .map(|letter| {
                json!({
                    "letter": letter,
                    "href": format!("{link_prefix}a/{letter}/"),
                })
            })
            .collect();
        let counts = json!({
            "packages": model.packages.len(),
            "versions": model.packages.iter().map(|p| p.versions.len()).sum::<usize>(),
        });
        ctx.insert("counts", Value::from_serialize(&counts));
        ctx.insert("packages", Value::from_serialize(&all_cards));
        ctx.insert("new_cards", Value::from_serialize(&new_cards));
        ctx.insert("updated_cards", Value::from_serialize(&updated_cards));
        ctx.insert("categories", Value::from_serialize(&category_links));
        ctx.insert("letters", Value::from_serialize(&letter_links));
        ctx.insert("new_count", Value::from(new_count));
        ctx.insert("updated_count", Value::from(updated_count));
        ctx.insert("new_href", Value::from(format!("{link_prefix}new/")));
        ctx.insert(
            "updated_href",
            Value::from(format!("{link_prefix}updated/")),
        );
        ctx.insert("all_href", Value::from(format!("{link_prefix}page/1/")));
        ctx.insert("page_size", Value::from(cfg.page_size));
        render_to(
            &env,
            "index.html.j2",
            &ctx,
            &out.join(&locale_prefix).join("index.html"),
        )?;
        pages += 1;

        // --- package / version pages --------------------------------------
        for pkg in &model.packages {
            let strings = package_strings(source, cfg, &pkg.name, lang, &strings)?;
            for view in &pkg.versions {
                let is_latest = view.key == pkg.latest;
                // A deep link exists for every version, including the latest.
                let version_dir = format!("p/{}/v/{}/", pkg.name, view.key);
                render_package_page(
                    &env,
                    cfg,
                    model,
                    pkg,
                    view,
                    is_latest,
                    lang,
                    &locale_prefix,
                    &version_dir,
                    &strings,
                    &icons,
                    out,
                )?;
                pages += 1;

                if is_latest {
                    let package_dir = format!("p/{}/", pkg.name);
                    render_package_page(
                        &env,
                        cfg,
                        model,
                        pkg,
                        view,
                        true,
                        lang,
                        &locale_prefix,
                        &package_dir,
                        &strings,
                        &icons,
                        out,
                    )?;
                    pages += 1;
                }
            }
        }

        // --- category / tag / letter / pagination pages --------------------
        for (slug, list) in &nav::categories(model) {
            let route = format!("c/{slug}/");
            let heading = format!(
                "{}: {}",
                strings["list.category"],
                group_label(&strings, slug)
            );
            render_list_page(
                &env,
                cfg,
                model,
                lang,
                &locale_prefix,
                &route,
                &heading,
                list,
                None,
                &strings,
                &icons,
                out,
            )?;
            pages += 1;
        }
        for (slug, list) in &nav::tags(model) {
            let route = format!("t/{slug}/");
            let heading = format!("{}: {slug}", strings["list.tag"]);
            render_list_page(
                &env,
                cfg,
                model,
                lang,
                &locale_prefix,
                &route,
                &heading,
                list,
                None,
                &strings,
                &icons,
                out,
            )?;
            pages += 1;
        }
        for (letter, list) in &nav::letters(model) {
            let route = format!("a/{letter}/");
            let heading = format!("{}: {letter}", strings["list.letter"]);
            render_list_page(
                &env,
                cfg,
                model,
                lang,
                &locale_prefix,
                &route,
                &heading,
                list,
                None,
                &strings,
                &icons,
                out,
            )?;
            pages += 1;
        }
        for (index, slice) in page_slices.iter().enumerate() {
            let n = index + 1;
            let route = format!("page/{n}/");
            let heading = format!("{} {n}", strings["list.page"]);
            let root_prefix = root_prefix_for(&format!("{locale_prefix}{route}"));
            let link_prefix = format!("{root_prefix}{locale_prefix}");
            let pagination = pagination_value(&link_prefix, n, page_slices.len());
            render_list_page(
                &env,
                cfg,
                model,
                lang,
                &locale_prefix,
                &route,
                &heading,
                slice,
                pagination,
                &strings,
                &icons,
                out,
            )?;
            pages += 1;
        }

        let new_heading = strings["section.new"].clone();
        render_list_page(
            &env,
            cfg,
            model,
            lang,
            &locale_prefix,
            "new/",
            &new_heading,
            &new_refs,
            None,
            &strings,
            &icons,
            out,
        )?;
        pages += 1;

        let updated_heading = strings["section.newest"].clone();
        render_list_page(
            &env,
            cfg,
            model,
            lang,
            &locale_prefix,
            "updated/",
            &updated_heading,
            &updated_refs,
            None,
            &strings,
            &icons,
            out,
        )?;
        pages += 1;

        if cfg.search {
            let heading = strings["search.title"].clone();
            render_list_page(
                &env,
                cfg,
                model,
                lang,
                &locale_prefix,
                "search/",
                &heading,
                &sorted,
                None,
                &strings,
                &icons,
                out,
            )?;
            pages += 1;
        }

        // --- 404 -----------------------------------------------------------
        let logical = "404.html";
        let root_prefix = root_prefix_for(&format!("{locale_prefix}{logical}"));
        let mut ctx = base_ctx(
            cfg,
            model,
            lang,
            &locale_prefix,
            logical,
            &strings,
            &root_prefix,
            &format!("{} — {}", strings["notfound.title"], cfg.title),
            &strings["notfound.text"],
        )?;
        ctx.insert("lang", Value::from(lang.clone()));
        render_to(
            &env,
            "404.html.j2",
            &ctx,
            &out.join(&locale_prefix).join("404.html"),
        )?;
        pages += 1;
    }

    Ok(pages)
}

#[allow(clippy::too_many_arguments)]
fn render_package_page(
    env: &Environment<'static>,
    cfg: &Config,
    model: &CatalogModel,
    pkg: &SitePackage,
    view: &VersionView,
    is_latest: bool,
    lang: &str,
    locale_prefix: &str,
    dir: &str,
    strings: &BTreeMap<String, String>,
    icons: &BTreeMap<String, String>,
    out: &Path,
) -> Result<()> {
    let root_prefix = root_prefix_for(&format!("{locale_prefix}{dir}"));
    let link_prefix = format!("{root_prefix}{locale_prefix}");
    let display_name = strings
        .get("display_name")
        .cloned()
        .or_else(|| pkg.display_name.clone())
        .unwrap_or_else(|| pkg.name.clone());
    let summary = strings
        .get("summary")
        .cloned()
        .or_else(|| view.summary.clone())
        .or_else(|| pkg.summary.clone())
        .unwrap_or_else(|| {
            // Never leak the site description into package metadata.
            format!(
                "{} {}-{} ({})",
                display_name, view.version, view.release, view.arch
            )
        });
    let mut ctx = base_ctx(
        cfg,
        model,
        lang,
        locale_prefix,
        dir,
        strings,
        &root_prefix,
        &format!("{display_name} — {}", cfg.title),
        &summary,
    )?;
    package_context(
        &mut ctx,
        cfg,
        pkg,
        view,
        is_latest,
        icons,
        &root_prefix,
        &link_prefix,
        locale_prefix,
    );
    let path = out
        .join(locale_prefix)
        .join(dir.trim_end_matches('/'))
        .join("index.html");
    render_to(env, "package.html.j2", &ctx, &path)
}

#[allow(clippy::too_many_arguments)]
fn render_list_page(
    env: &Environment<'static>,
    cfg: &Config,
    model: &CatalogModel,
    lang: &str,
    locale_prefix: &str,
    route: &str,
    heading: &str,
    list: &[&SitePackage],
    pagination: Option<serde_json::Value>,
    strings: &BTreeMap<String, String>,
    icons: &BTreeMap<String, String>,
    out: &Path,
) -> Result<()> {
    let root_prefix = root_prefix_for(&format!("{locale_prefix}{route}"));
    let link_prefix = format!("{root_prefix}{locale_prefix}");
    let mut ctx = base_ctx(
        cfg,
        model,
        lang,
        locale_prefix,
        route,
        strings,
        &root_prefix,
        &format!("{heading} — {}", cfg.title),
        heading,
    )?;
    let all_cards = build_cards(cfg, model, icons, &root_prefix, &link_prefix);
    let list_cards: Vec<Value> = list
        .iter()
        .filter_map(|pkg| all_cards.get(&pkg.name).cloned())
        .collect();
    ctx.insert("heading", Value::from(heading.to_string()));
    let (heading_count, heading_count_key) = if route == "new/" {
        (Some(list.len()), "new")
    } else if route == "updated/" {
        (Some(list.len()), "updated")
    } else {
        (None, "")
    };
    ctx.insert("heading_count", Value::from(heading_count));
    ctx.insert("heading_count_key", Value::from(heading_count_key));
    ctx.insert("cards", Value::from_serialize(&list_cards));
    ctx.insert("pagination", Value::from_serialize(&pagination));
    ctx.insert("page_size", Value::from(cfg.page_size));
    ctx.insert("search_page", Value::from(route == "search/"));
    let runtime_grid = if !cfg.runtime_enabled {
        ""
    } else if route == "search/" {
        "all"
    } else if route == "new/" {
        "new"
    } else if route == "updated/" {
        "updated"
    } else {
        ""
    };
    ctx.insert("runtime_grid", Value::from(runtime_grid));
    let path = out
        .join(locale_prefix)
        .join(route.trim_end_matches('/'))
        .join("index.html");
    render_to(env, "list.html.j2", &ctx, &path)
}

fn group_label(strings: &BTreeMap<String, String>, slug: &str) -> String {
    strings
        .get(&format!("group.{slug}"))
        .cloned()
        .unwrap_or_else(|| slug.to_string())
}

fn pagination_value(link_prefix: &str, page: usize, total: usize) -> Option<serde_json::Value> {
    if total <= 1 {
        return None;
    }
    let prev = (page > 1).then(|| format!("{link_prefix}page/{}/", page - 1));
    let next = (page < total).then(|| format!("{link_prefix}page/{}/", page + 1));
    Some(json!({
        "page": page,
        "total": total,
        "prev": prev,
        "next": next,
    }))
}

fn build_env() -> Result<Environment<'static>> {
    let mut env = Environment::new();
    env.set_auto_escape_callback(|name| {
        let ext = name.rsplit('.').next().unwrap_or("");
        if matches!(ext, "html" | "htm" | "j2") {
            AutoEscape::Html
        } else {
            AutoEscape::None
        }
    });
    env.add_template("base.html.j2", BASE)?;
    env.add_template("macros.html.j2", MACROS)?;
    env.add_template("index.html.j2", INDEX)?;
    env.add_template("package.html.j2", PACKAGE)?;
    env.add_template("list.html.j2", LIST)?;
    env.add_template("404.html.j2", NOT_FOUND)?;
    Ok(env)
}

#[allow(clippy::too_many_arguments)]
fn base_ctx(
    cfg: &Config,
    model: &CatalogModel,
    lang: &str,
    locale_prefix: &str,
    logical: &str,
    strings: &BTreeMap<String, String>,
    root_prefix: &str,
    title: &str,
    description: &str,
) -> Result<PageContext> {
    let mut ctx = BTreeMap::new();
    let path = format!("{locale_prefix}{logical}");
    let canonical = abs_url(cfg, &path);

    let mut alternates = Vec::new();
    for other in &cfg.languages {
        let other_prefix = if other == &cfg.languages[0] {
            String::new()
        } else {
            format!("{other}/")
        };
        alternates.push(json!({
            "lang": other,
            "href": abs_url(cfg, &format!("{other_prefix}{logical}")),
        }));
    }

    let alt = cfg.languages.iter().find(|l| l.as_str() != lang);
    let (alt_href, alt_lang, alt_label) = match alt {
        Some(other) => {
            let other_prefix = if other == &cfg.languages[0] {
                String::new()
            } else {
                format!("{other}/")
            };
            (
                format!("{root_prefix}{other_prefix}{logical}"),
                other.clone(),
                strings
                    .get("nav.switch_label")
                    .cloned()
                    .unwrap_or_else(|| other.clone()),
            )
        }
        None => (String::new(), String::new(), String::new()),
    };

    ctx.insert("lang", Value::from(lang.to_string()));
    ctx.insert("title", Value::from(title.to_string()));
    ctx.insert("description", Value::from(description.to_string()));
    ctx.insert("canonical", Value::from(canonical.clone()));
    ctx.insert("alternates", Value::from_serialize(&alternates));
    ctx.insert("site_title", Value::from(cfg.title.clone()));
    ctx.insert("site_description", Value::from(cfg.description.clone()));
    ctx.insert("root_prefix", Value::from(root_prefix.to_string()));
    ctx.insert("locale_prefix", Value::from(locale_prefix.to_string()));
    let home = format!("{root_prefix}{locale_prefix}");
    ctx.insert(
        "home_href",
        Value::from(if home.is_empty() {
            "./".to_string()
        } else {
            home
        }),
    );
    ctx.insert("strings", Value::from_serialize(strings));
    ctx.insert("alt_href", Value::from(alt_href));
    ctx.insert("alt_lang", Value::from(alt_lang));
    ctx.insert("alt_label", Value::from(alt_label));
    ctx.insert("generator", Value::from(model.generator.clone()));
    ctx.insert("index_updated", Value::from(model.index_updated.clone()));
    ctx.insert("runtime_enabled", Value::from(cfg.runtime_enabled));
    ctx.insert(
        "runtime_refresh_ms",
        Value::from(cfg.runtime_refresh_secs * 1000),
    );
    ctx.insert("runtime_kind", Value::from(cfg.runtime_kind.clone()));
    ctx.insert(
        "runtime_source",
        Value::from(cfg.runtime_source.clone().unwrap_or_default()),
    );
    ctx.insert(
        "runtime_sources",
        Value::from(cfg.runtime_sources.join(",")),
    );
    ctx.insert(
        "runtime_proxy",
        Value::from(cfg.runtime_proxy.clone().unwrap_or_default()),
    );
    ctx.insert(
        "runtime_link_prefix",
        Value::from(format!("{root_prefix}{locale_prefix}")),
    );
    ctx.insert("runtime_index_root", Value::from(model.index_root));
    ctx.insert(
        "runtime_repo",
        Value::from(scheme_repo_source(cfg).unwrap_or_default()),
    );
    ctx.insert(
        "runtime_sw_href",
        Value::from(if cfg.runtime_enabled && cfg.service_worker {
            format!("{root_prefix}{}", assets::SW_HREF)
        } else {
            String::new()
        }),
    );
    ctx.insert("csp", Value::from(build_csp(cfg)));
    ctx.insert("search_enabled", Value::from(cfg.search));
    ctx.insert(
        "feed_rss_href",
        Value::from(format!("{root_prefix}{locale_prefix}feed.xml")),
    );
    ctx.insert(
        "feed_atom_href",
        Value::from(format!("{root_prefix}{locale_prefix}atom.xml")),
    );
    let json_ld = json!({
        "@context": "https://schema.org",
        "@type": "WebSite",
        "name": cfg.title,
        "description": cfg.description,
        "url": canonical.clone(),
    });
    ctx.insert("json_ld", Value::from_serialize(&json_ld));
    Ok(ctx)
}

fn write_package_meta(model: &CatalogModel, out: &Path) -> Result<()> {
    for pkg in &model.packages {
        let bytes = serde_json::to_vec_pretty(pkg)?;
        let path = out
            .join("data/packages")
            .join(format!("{}.json", assets::safe_file_name(&pkg.name)));
        write_atomic(&path, &bytes)?;
    }
    Ok(())
}

fn write_search_json(model: &CatalogModel, out: &Path) -> Result<()> {
    let mut list: Vec<serde_json::Value> = Vec::new();
    for pkg in &model.packages {
        let Some(view) = pkg.versions.last() else {
            continue;
        };
        list.push(json!({
            "name": pkg.name,
            "display_name": pkg.display_name.clone().unwrap_or_else(|| pkg.name.clone()),
            "summary": pkg.summary.clone().unwrap_or_default(),
            "categories": pkg.categories,
            "tags": pkg.tags,
            "version": view.version,
            "href": format!("p/{}/", pkg.name),
        }));
    }
    list.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or("")
            .cmp(b["name"].as_str().unwrap_or(""))
    });
    let bytes = serde_json::to_vec_pretty(&list)?;
    write_atomic(&out.join("data/search.json"), &bytes)
}

fn build_csp(cfg: &Config) -> String {
    let script = if cfg.runtime_enabled || cfg.search {
        "'self'"
    } else {
        "'none'"
    };
    let mut origins: Vec<String> = if cfg.runtime_enabled {
        cfg.runtime_sources
            .iter()
            .filter_map(|u| origin_of(u))
            .collect()
    } else {
        Vec::new()
    };
    let secure_page = cfg
        .base_url
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("https://");
    if secure_page {
        if let Some(proxy) = &cfg.runtime_proxy {
            if let Some(origin) = origin_of(proxy) {
                origins.push(origin);
            }
        }
        origins.retain(|o| o.starts_with("https://"));
    }
    origins.sort();
    origins.dedup();
    let connect = if cfg.runtime_enabled {
        if origins.is_empty() {
            "'self'".to_string()
        } else {
            format!("'self' {}", origins.join(" "))
        }
    } else if cfg.search {
        // site.js fetches data/search.json from the same origin.
        "'self'".to_string()
    } else {
        "'none'".to_string()
    };
    let img = if origins.is_empty() {
        "'self'".to_string()
    } else {
        format!("'self' {}", origins.join(" "))
    };
    format!(
        "default-src 'self'; img-src {img}; style-src 'self'; script-src {script}; connect-src {connect}; object-src 'none'; base-uri 'none'"
    )
}

fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    if host.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{host}"))
}

#[allow(clippy::too_many_arguments)]
fn package_context(
    ctx: &mut PageContext,
    cfg: &Config,
    pkg: &SitePackage,
    view: &VersionView,
    is_latest: bool,
    icons: &BTreeMap<String, String>,
    root_prefix: &str,
    link_prefix: &str,
    locale_prefix: &str,
) {
    let display_name = pkg.display_name.clone().unwrap_or_else(|| pkg.name.clone());
    let summary = view
        .summary
        .clone()
        .or_else(|| pkg.summary.clone())
        .unwrap_or_default();
    let description = view
        .description
        .clone()
        .or_else(|| pkg.description.clone())
        .unwrap_or_default();
    let description_html = Value::from_safe_string(markdown::to_html(&description));
    let size = if view.kind == "bundle" {
        assets::format_size(view.bundle_size.unwrap_or(view.sif_size))
    } else {
        assets::format_size(view.sif_size)
    };
    let ipfs_url = view
        .ipfs_cid
        .as_deref()
        .filter(|c| !c.is_empty())
        .map(|cid| format!("https://ipfs.io/ipfs/{cid}"));
    let start_href = view
        .ipfs_cid
        .as_deref()
        .filter(|c| is_cid(c))
        .map(|c| format!("appspec://{c}"))
        .unwrap_or_default();
    let install_href = view
        .ipfs_cid
        .as_deref()
        .filter(|c| is_cid(c))
        .map(|c| install_uri(c, cfg, &pkg.name, &view.key))
        .unwrap_or_default();
    let homepage = view.url.clone().or_else(|| pkg.url.clone());

    let package = json!({
        "name": pkg.name,
        "key": view.key,
        "display_name": pkg.display_name.clone().unwrap_or_else(|| pkg.name.clone()),
        "summary": summary.clone(),
        "version": view.version,
        "release": view.release,
        "epoch": view.epoch,
        "arch": view.arch,
        "kind": view.kind,
        "license": view.license,
        "is_latest": is_latest,
        "is_bundle": view.kind == "bundle",
        "size": size,
        "sif_sha256": view.sif_sha256,
        "built_at": view.built_at,
        "generator": view.generator,
        "base_digest": view.base_digest,
        "requires": view.requires,
        "provides": view.provides,
        "conflicts": view.conflicts,
        "ipfs_url": ipfs_url,
        "ipfs_cid": view.ipfs_cid,
        "start_href": start_href,
        "install_href": install_href,
        "homepage": homepage,
        "source": pkg.source_url,
        "documentation": pkg.documentation_url,
        "meta_href": format!(
            "{root_prefix}data/packages/{}.json",
            assets::safe_file_name(&pkg.name)
        ),
    });

    let versions_total = pkg.versions.len();
    let mut versions = Vec::new();
    let mut older_versions = Vec::new();
    // Newest first: the three latest releases stay visible, the rest collapse.
    for (index, v) in pkg.versions.iter().rev().enumerate() {
        let start_href = v
            .ipfs_cid
            .as_deref()
            .filter(|c| is_cid(c))
            .map(|c| format!("appspec://{c}"))
            .unwrap_or_default();
        let install_href = v
            .ipfs_cid
            .as_deref()
            .filter(|c| is_cid(c))
            .map(|c| install_uri(c, cfg, &pkg.name, &v.key))
            .unwrap_or_default();
        let view = json!({
            "version": v.version,
            "release": v.release,
            "key": v.key,
            "arch": v.arch,
            "built_at": v.built_at,
            "size": assets::format_size(v.sif_size),
            "is_latest": v.key == pkg.latest,
            "ipfs_cid": v.ipfs_cid,
            "start_href": start_href,
            "install_href": install_href,
            "href": format!("{link_prefix}p/{}/v/{}/", pkg.name, v.key),
        });
        if index < 3 {
            versions.push(view);
        } else {
            older_versions.push(view);
        }
    }
    let older_count = older_versions.len();

    ctx.insert("package", Value::from_serialize(&package));
    ctx.insert("description_html", description_html);
    ctx.insert("versions", Value::from_serialize(&versions));
    ctx.insert("older_versions", Value::from_serialize(&older_versions));
    ctx.insert("older_count", Value::from(older_count));
    ctx.insert("versions_total", Value::from(versions_total));
    ctx.insert(
        "bundle_components",
        Value::from_serialize(Vec::<String>::new()),
    );
    ctx.insert(
        "icon_href",
        Value::from(icon_href(root_prefix, icons, &pkg.name)),
    );
    let shots: Vec<serde_json::Value> = pkg
        .screenshots
        .iter()
        .map(|s| {
            json!({
                "file": s.file,
                "alt": s.alt,
                "caption": s.caption,
                "href": assets::shot_href(root_prefix, &pkg.name, &s.file),
            })
        })
        .collect();
    ctx.insert("shots", Value::from_serialize(&shots));
    let json_ld_description = if summary.is_empty() {
        format!(
            "{} {}-{} ({})",
            display_name, view.version, view.release, view.arch
        )
    } else {
        summary.clone()
    };
    let json_ld = json!({
        "@context": "https://schema.org",
        "@type": "SoftwareApplication",
        "name": display_name,
        "description": json_ld_description,
        "url": abs_url(cfg, &format!("{}/p/{}/", locale_prefix.trim_end_matches('/'), pkg.name)),
    });
    ctx.insert("json_ld", Value::from_serialize(&json_ld));
}
fn build_cards(
    cfg: &Config,
    model: &CatalogModel,
    icons: &BTreeMap<String, String>,
    root_prefix: &str,
    link_prefix: &str,
) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for pkg in &model.packages {
        let Some(view) = pkg.versions.last() else {
            continue;
        };
        let versions_count = pkg
            .versions
            .iter()
            .map(|v| v.version.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let cid = view
            .ipfs_cid
            .as_deref()
            .filter(|c| is_cid(c))
            .map(|c| format!("appspec://{c}"))
            .unwrap_or_default();
        let install_href = view
            .ipfs_cid
            .as_deref()
            .filter(|c| is_cid(c))
            .map(|c| install_uri(c, cfg, &pkg.name, &view.key))
            .unwrap_or_default();
        let source_href = pkg
            .source_url
            .clone()
            .or_else(|| pkg.url.clone())
            .unwrap_or_default();
        let card = json!({
            "name": pkg.name,
            "display_name": pkg.display_name.clone().unwrap_or_else(|| pkg.name.clone()),
            "summary": pkg.summary.clone().unwrap_or_default(),
            "version": view.version,
            "arch": view.arch,
            "license": pkg.license,
            "kind": pkg.kind,
            "categories": pkg.categories,
            "tags": pkg.tags,
            "featured": pkg.featured,
            "rank": pkg.rank,
            "accent": pkg.accent,
            "href": format!("{link_prefix}p/{}/", pkg.name),
            "icon_href": icon_href(root_prefix, icons, &pkg.name),
            "versions_count": versions_count,
            "releases_count": pkg.versions.len(),
            "start_href": cid,
            "install_href": install_href,
            "source_href": source_href,
        });
        out.insert(pkg.name.clone(), Value::from_serialize(&card));
    }
    out
}

/// Network repository source that a stock client can use for
/// `appspec://<cid>?=install&repo=...`. Local filesystem sources are
/// intentionally not embedded into public HTML.
fn scheme_repo_source(cfg: &Config) -> Option<String> {
    match cfg.source.kind.as_str() {
        "ipns" => cfg.source.ipns.as_deref().map(|n| format!("ipns://{n}")),
        "ipfs" => cfg.source.ipfs.as_deref().map(|c| format!("ipfs://{c}")),
        "http" => cfg
            .source
            .url
            .as_deref()
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .map(str::to_string),
        _ => None,
    }
}

fn uri_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn install_uri(cid: &str, cfg: &Config, package: &str, version_key: &str) -> String {
    let mut uri = format!("appspec://{cid}?=install");
    if let Some(repo) = scheme_repo_source(cfg) {
        uri.push_str("&repo=");
        uri.push_str(&uri_encode(&repo));
        uri.push_str("&name=");
        uri.push_str(&uri_encode(package));
        uri.push_str("&version=");
        uri.push_str(&uri_encode(version_key));
    }
    uri
}

fn is_cid(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn icon_href(root_prefix: &str, icons: &BTreeMap<String, String>, package: &str) -> String {
    match icons.get(package) {
        Some(file) => format!("{root_prefix}assets/icons/{file}"),
        None => format!("{root_prefix}assets/{}", assets::PLACEHOLDER_NAME),
    }
}

fn copy_icons(
    model: &CatalogModel,
    source: &Source,
    cfg: &Config,
    out: &Path,
) -> Result<BTreeMap<String, String>> {
    let mut icons = BTreeMap::new();
    for pkg in &model.packages {
        // Prefer the newest version that actually has an icon: a release may
        // drop its icon while an older one is still perfectly usable.
        for view in pkg.versions.iter().rev() {
            let Some(original) = &view.icon_filename else {
                continue;
            };
            let rel = format!("packages/{}/{}/{}", pkg.name, view.key, original);
            let bytes = match view.icon_data.clone() {
                Some(bytes) => Some(bytes),
                None => match source.read_asset(&rel) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!(
                            "warning: icon {} for {} unreadable ({e:#}); fallback used",
                            rel, pkg.name
                        );
                        None
                    }
                },
            };
            let Some(bytes) = bytes else {
                continue;
            };
            let path = assets::write_icon(out, &pkg.name, original, &bytes)?;
            if let Some(name) = path.file_name() {
                icons.insert(pkg.name.clone(), name.to_string_lossy().to_string());
            }
            break;
        }
    }

    let mut builtin_used: Vec<&'static super::builtin_icons::BuiltinIcon> = Vec::new();
    for pkg in &model.packages {
        if icons.contains_key(&pkg.name) {
            continue;
        }
        let Some(icon) = super::builtin_icons::find(&pkg.name) else {
            continue;
        };
        let path = assets::write_icon(out, &pkg.name, icon.filename, icon.bytes)?;
        if let Some(name) = path.file_name() {
            icons.insert(pkg.name.clone(), name.to_string_lossy().to_string());
            builtin_used.push(icon);
        }
    }

    let mut used_thesvg = false;
    if cfg.icons_thesvg {
        if let Some(resolver) = super::thesvg::load_resolver(cfg) {
            for pkg in &model.packages {
                if icons.contains_key(&pkg.name) {
                    continue;
                }
                match super::thesvg::icon_for(cfg, &resolver, &pkg.name) {
                    Ok(Some(bytes)) => {
                        let path = assets::write_icon(out, &pkg.name, "icon.svg", &bytes)?;
                        if let Some(name) = path.file_name() {
                            icons.insert(pkg.name.clone(), name.to_string_lossy().to_string());
                            used_thesvg = true;
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        eprintln!(
                            "warning: thesvg icon for {} failed ({e:#}); placeholder used",
                            pkg.name
                        );
                    }
                }
            }
        }
    }

    let mut attribution = String::new();
    if used_thesvg {
        attribution.push_str(&super::thesvg::attribution_text(cfg));
    }
    attribution.push_str(&super::builtin_icons::attribution(&builtin_used));
    if !attribution.is_empty() {
        assets::write_attribution(out, &attribution)?;
    }

    // Last resort: deterministic monogram instead of an empty placeholder.
    for pkg in &model.packages {
        if icons.contains_key(&pkg.name) {
            continue;
        }
        let path = assets::write_monogram(out, &pkg.name)?;
        if let Some(name) = path.file_name() {
            icons.insert(pkg.name.clone(), name.to_string_lossy().to_string());
        }
    }
    Ok(icons)
}

fn copy_shots(model: &CatalogModel, source: &Source, cfg: &Config, out: &Path) -> Result<()> {
    for pkg in &model.packages {
        if pkg.screenshots.is_empty() {
            continue;
        }
        for shot in &pkg.screenshots {
            let rel = format!("screenshots/{}", shot.file);
            match source.read_catalog_file(cfg, &pkg.name, &rel) {
                Ok(Some(bytes)) => {
                    assets::write_shot(out, &pkg.name, &shot.file, &bytes)?;
                }
                Ok(None) => {}
                Err(e) => eprintln!(
                    "warning: screenshot {} for {} unreadable ({e:#})",
                    rel, pkg.name
                ),
            }
        }
    }
    Ok(())
}

pub(crate) fn write_sitemap(cfg: &Config, model: &CatalogModel, out: &Path) -> Result<usize> {
    let routes = sitemap_routes(cfg, model);
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\" xmlns:xhtml=\"http://www.w3.org/1999/xhtml\">\n");
    let mut count = 0usize;
    for route in &routes {
        let mut urls: Vec<(String, String)> = Vec::new();
        for lang in &cfg.languages {
            let prefix = locale_prefix(lang, &cfg.languages);
            urls.push((lang.clone(), abs_url(cfg, &format!("{prefix}{route}"))));
        }
        xml.push_str("  <url>\n");
        xml.push_str(&format!("    <loc>{}</loc>\n", urls[0].1));
        xml.push_str(&format!("    <lastmod>{}</lastmod>\n", model.index_updated));
        for (lang, loc) in &urls {
            xml.push_str(&format!(
                "    <xhtml:link rel=\"alternate\" hreflang=\"{lang}\" href=\"{loc}\"/>\n"
            ));
        }
        xml.push_str("  </url>\n");
        count += 1;
    }
    xml.push_str("</urlset>\n");
    write_atomic(&out.join("sitemap.xml"), xml.as_bytes())?;
    Ok(count)
}

pub(crate) fn write_robots(cfg: &Config, out: &Path) -> Result<()> {
    let text = format!(
        "User-agent: *\nAllow: /\nSitemap: {}\n",
        abs_url(cfg, "sitemap.xml")
    );
    write_atomic(&out.join("robots.txt"), text.as_bytes())?;
    Ok(())
}

pub(crate) fn write_nojekyll(out: &Path) -> Result<()> {
    write_atomic(&out.join(".nojekyll"), b"")?;
    Ok(())
}

fn locale_prefix(lang: &str, languages: &[String]) -> String {
    if languages.first().map(String::as_str) == Some(lang) {
        String::new()
    } else {
        format!("{lang}/")
    }
}

fn package_strings(
    source: &Source,
    cfg: &Config,
    pkg_name: &str,
    lang: &str,
    global: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    let mut out = global.clone();
    if let Some(overlay) = i18n::package_overlay(source, cfg, pkg_name, lang)? {
        for (k, v) in overlay {
            out.insert(k, v);
        }
    }
    Ok(out)
}

fn sitemap_routes(cfg: &Config, model: &CatalogModel) -> Vec<String> {
    let mut routes = vec![String::new()];
    for pkg in &model.packages {
        routes.push(format!("p/{}/", pkg.name));
        for v in &pkg.versions {
            routes.push(format!("p/{}/v/{}/", pkg.name, v.key));
        }
    }
    for slug in nav::categories(model).keys() {
        routes.push(format!("c/{slug}/"));
    }
    for slug in nav::tags(model).keys() {
        routes.push(format!("t/{slug}/"));
    }
    for letter in nav::letter_index(model) {
        routes.push(format!("a/{letter}/"));
    }
    routes.push("new/".to_string());
    routes.push("updated/".to_string());
    if cfg.search {
        routes.push("search/".to_string());
    }
    let refs: Vec<&SitePackage> = model.packages.iter().collect();
    let total = nav::paginate(&refs, cfg.page_size).len();
    for n in 1..=total {
        routes.push(format!("page/{n}/"));
    }
    routes
}

fn render_to(
    env: &Environment<'static>,
    template: &str,
    ctx: &PageContext,
    path: &Path,
) -> Result<()> {
    let tmpl = env
        .get_template(template)
        .with_context(|| format!("loading template {template}"))?;
    let rendered = tmpl
        .render(ctx)
        .with_context(|| format!("rendering {template}"))?;
    // minijinja's HTML autoescape escapes `/` as `&#x2f;` (valid but noisy in
    // URLs). User content is escaped as `&amp;#x2f;`, so this replacement only
    // affects characters that were escaped by the template engine itself.
    let rendered = rendered.replace("&#x2f;", "/").replace("&#47;", "/");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_atomic(path, rendered.as_bytes())
}

pub(crate) fn abs_url(cfg: &Config, path: &str) -> String {
    let base = cfg.base_url.trim_end_matches('/');
    let p = path.trim_start_matches('/');
    if base.is_empty() {
        if p.is_empty() {
            "/".to_string()
        } else {
            format!("/{p}")
        }
    } else if p.is_empty() {
        format!("{base}/")
    } else {
        format!("{base}/{p}")
    }
}

fn root_prefix_for(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    let depth = if trimmed.is_empty() {
        0
    } else if path.ends_with('/') {
        trimmed.split('/').count()
    } else {
        trimmed.split('/').count().saturating_sub(1)
    };
    "../".repeat(depth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_prefix_depths() {
        assert_eq!(root_prefix_for(""), "");
        assert_eq!(root_prefix_for("index.html"), "");
        assert_eq!(root_prefix_for("404.html"), "");
        assert_eq!(root_prefix_for("p/foo/"), "../../");
        assert_eq!(root_prefix_for("p/foo/v/1.0-1/"), "../../../../");
        assert_eq!(root_prefix_for("ru/"), "../");
        assert_eq!(root_prefix_for("ru/p/foo/"), "../../../");
    }

    #[test]
    fn absolute_urls() {
        let cfg = Config {
            title: "t".into(),
            description: "".into(),
            base_url: "https://example.org/app/".into(),
            languages: vec!["en".into(), "ru".into()],
            out: "public".into(),
            page_size: 48,
            search: false,
            feeds: true,
            theme: "default".into(),
            strict: false,
            clean: false,
            check: false,
            index_only: false,
            jobs: 1,
            json: false,
            runtime_enabled: false,
            runtime_refresh_secs: 3600,
            runtime_kind: "local".into(),
            runtime_source: None,
            runtime_sources: Vec::new(),
            runtime_proxy: None,
            service_worker: false,
            runtime_cache: "localStorage".into(),
            icons_thesvg: false,
            thesvg_ref: crate::site::thesvg::DEFAULT_REF.into(),
            thesvg_base: crate::site::thesvg::DEFAULT_BASE.into(),
            icons_cache: std::env::temp_dir(),
            source: Default::default(),
            catalog_dir: None,
        };
        assert_eq!(abs_url(&cfg, ""), "https://example.org/app/");
        assert_eq!(abs_url(&cfg, "p/foo/"), "https://example.org/app/p/foo/");
    }
}
