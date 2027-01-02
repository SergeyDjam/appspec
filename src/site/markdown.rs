//! Markdown → HTML на этапе сборки.
//!
//! Raw HTML экранируется, URL проверяются по allowlist. Без этого метаданные
//! пакета превратились бы в исполняемый HTML на статической странице (RD-2/3).

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd};

const ALLOWED_SCHEMES: [&str; 5] = ["http", "https", "ipfs", "ipns", "mailto"];

pub fn to_html(text: &str) -> String {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;

    let parser = Parser::new_ext(text, options);
    let mut dropped = 0usize;
    let events: Vec<Event<'_>> = parser
        .map(|event| match event {
            Event::Html(s) | Event::InlineHtml(s) => Event::Text(s),
            Event::Start(Tag::Link { dest_url, .. }) if !url_allowed(&dest_url) => {
                dropped += 1;
                Event::Text(CowStr::Borrowed(""))
            }
            Event::Start(Tag::Image { dest_url, .. }) if !url_allowed(&dest_url) => {
                dropped += 1;
                Event::Text(CowStr::Borrowed(""))
            }
            Event::End(TagEnd::Link | TagEnd::Image) if dropped > 0 => {
                dropped -= 1;
                Event::Text(CowStr::Borrowed(""))
            }
            other => other,
        })
        .collect();

    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, events.into_iter());
    out
}

pub fn url_allowed(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('/') {
        return true;
    }
    if trimmed.contains("://") || trimmed.starts_with("mailto:") {
        let scheme = trimmed
            .split_once(':')
            .map(|(s, _)| s.to_ascii_lowercase())
            .unwrap_or_default();
        return ALLOWED_SCHEMES.contains(&scheme.as_str());
    }
    // relative path or `foo/bar`
    !trimmed
        .chars()
        .next()
        .map(|c| c.is_ascii_alphabetic() && trimmed.contains(':'))
        .unwrap_or(false)
}

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_basics() {
        let html = to_html("# Title\n\nA **bold** word and [link](https://example.org).\n");
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("href=\"https://example.org\""));
    }

    #[test]
    fn raw_html_is_escaped() {
        let html = to_html("<script>alert(1)</script>\n\n<img onerror=x>");
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn javascript_links_are_removed() {
        let html = to_html("[click](javascript:alert(1)) and [ok](https://example.org)");
        assert!(!html.contains("javascript:"));
        assert!(html.contains("href=\"https://example.org\""));
        assert!(html.contains("click"));
    }
}
