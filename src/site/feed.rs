//! RSS 2.0 and Atom feeds for the generated storefront.

use anyhow::Result;
use std::path::Path;

use super::config::Config;
use super::model::{CatalogModel, SitePackage};
use super::nav;
use super::output::write_atomic;
use super::render::abs_url;

pub fn write(cfg: &Config, model: &CatalogModel, out: &Path) -> Result<()> {
    let mut packages: Vec<&SitePackage> = model.packages.iter().collect();
    nav::sort_packages(&mut packages);

    for (index, lang) in cfg.languages.iter().enumerate() {
        let prefix = if index == 0 {
            String::new()
        } else {
            format!("{lang}/")
        };
        let home = abs_url(cfg, &prefix);
        let rss_href = abs_url(cfg, &format!("{prefix}feed.xml"));
        let atom_href = abs_url(cfg, &format!("{prefix}atom.xml"));

        let rss = render_rss(cfg, model, &packages, &prefix, &home, &rss_href);
        let atom = render_atom(cfg, model, &packages, &prefix, &home, &atom_href);

        let dir = out.join(&prefix);
        std::fs::create_dir_all(&dir)?;
        write_atomic(&dir.join("feed.xml"), rss.as_bytes())?;
        write_atomic(&dir.join("atom.xml"), atom.as_bytes())?;
    }
    Ok(())
}

fn render_rss(
    cfg: &Config,
    model: &CatalogModel,
    packages: &[&SitePackage],
    prefix: &str,
    home: &str,
    self_href: &str,
) -> String {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<rss version=\"2.0\" xmlns:atom=\"http://www.w3.org/2005/Atom\">\n");
    xml.push_str("  <channel>\n");
    xml.push_str(&format!("    <title>{}</title>\n", esc(&cfg.title)));
    xml.push_str(&format!("    <link>{}</link>\n", esc(home)));
    xml.push_str(&format!(
        "    <description>{}</description>\n",
        esc(&cfg.description)
    ));
    let language = if prefix.is_empty() {
        cfg.languages.first().map(String::as_str).unwrap_or("en")
    } else {
        prefix.trim_end_matches('/')
    };
    xml.push_str(&format!("    <language>{}</language>\n", esc(language)));
    xml.push_str(&format!(
        "    <lastBuildDate>{}</lastBuildDate>\n",
        esc(&model.index_updated)
    ));
    xml.push_str(&format!(
        "    <atom:link href=\"{}\" rel=\"self\" type=\"application/rss+xml\"/>\n",
        esc(self_href)
    ));
    for pkg in packages {
        let Some(view) = pkg.versions.last() else {
            continue;
        };
        let link = abs_url(cfg, &format!("{prefix}p/{}/", pkg.name));
        let title = format!(
            "{} {}-{}",
            pkg.display_name.as_deref().unwrap_or(&pkg.name),
            view.version,
            view.release
        );
        let date = if view.built_at.is_empty() {
            &model.index_updated
        } else {
            &view.built_at
        };
        xml.push_str("    <item>\n");
        xml.push_str(&format!("      <title>{}</title>\n", esc(&title)));
        xml.push_str(&format!("      <link>{}</link>\n", esc(&link)));
        xml.push_str(&format!(
            "      <guid isPermaLink=\"true\">{}</guid>\n",
            esc(&link)
        ));
        xml.push_str(&format!("      <pubDate>{}</pubDate>\n", esc(date)));
        xml.push_str(&format!(
            "      <description>{}</description>\n",
            esc(pkg.summary.as_deref().unwrap_or(""))
        ));
        xml.push_str("    </item>\n");
    }
    xml.push_str("  </channel>\n</rss>\n");
    xml
}

fn render_atom(
    cfg: &Config,
    model: &CatalogModel,
    packages: &[&SitePackage],
    prefix: &str,
    home: &str,
    self_href: &str,
) -> String {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
    xml.push_str(&format!("  <title>{}</title>\n", esc(&cfg.title)));
    xml.push_str(&format!("  <id>{}</id>\n", esc(home)));
    xml.push_str(&format!("  <link href=\"{}\"/>\n", esc(home)));
    xml.push_str(&format!(
        "  <link href=\"{}\" rel=\"self\" type=\"application/atom+xml\"/>\n",
        esc(self_href)
    ));
    xml.push_str(&format!(
        "  <updated>{}</updated>\n",
        esc(&model.index_updated)
    ));
    xml.push_str(&format!(
        "  <subtitle>{}</subtitle>\n",
        esc(&cfg.description)
    ));
    for pkg in packages {
        let Some(view) = pkg.versions.last() else {
            continue;
        };
        let link = abs_url(cfg, &format!("{prefix}p/{}/", pkg.name));
        let title = format!(
            "{} {}-{}",
            pkg.display_name.as_deref().unwrap_or(&pkg.name),
            view.version,
            view.release
        );
        let date = if view.built_at.is_empty() {
            &model.index_updated
        } else {
            &view.built_at
        };
        xml.push_str("  <entry>\n");
        xml.push_str(&format!("    <title>{}</title>\n", esc(&title)));
        xml.push_str(&format!(
            "    <id>urn:appspec:package:{}</id>\n",
            esc(&pkg.name)
        ));
        xml.push_str(&format!("    <link href=\"{}\"/>\n", esc(&link)));
        xml.push_str(&format!("    <updated>{}</updated>\n", esc(date)));
        xml.push_str(&format!(
            "    <summary>{}</summary>\n",
            esc(pkg.summary.as_deref().unwrap_or(""))
        ));
        xml.push_str("  </entry>\n");
    }
    xml.push_str("</feed>\n");
    xml
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::esc;

    #[test]
    fn xml_escape() {
        assert_eq!(esc("a<b&c\"d'"), "a&lt;b&amp;c&quot;d&apos;");
    }
}
