mod common;

use appspec::site::cli::{BuildArgs, Command};
use common::{fixture_repo, TempDir};

fn build(search: bool, runtime: bool) -> (TempDir, i32) {
    let out = TempDir::new("search");
    let args = BuildArgs {
        root: Some(fixture_repo()),
        out: Some(out.path.clone()),
        search,
        runtime,
        no_runtime: !runtime,
        json: true,
        ..Default::default()
    };
    let code = appspec::site::run(Command::Build(args)).unwrap();
    (out, code)
}

#[test]
fn search_assets_and_json_are_generated() {
    let (out, code) = build(true, false);
    assert_eq!(code, 0);

    let js = std::fs::read(out.join("assets/site.js")).unwrap();
    assert!(js.len() <= 5 * 1024, "site.js too big: {}", js.len());
    let text = String::from_utf8(js).unwrap();
    assert!(!text.contains("import "));
    assert!(!text.contains("require("));
    assert!(!text.contains("http://") && !text.contains("https://"));

    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("id=\"search\""));
    assert!(index.contains("class=\"search-submit\""));
    assert!(index.contains("name=\"q\""));
    assert!(index.contains("assets/site.js"));
    assert!(index.contains("script-src 'self'"));
    assert!(
        index.contains("connect-src 'self'"),
        "search fetches search.json from the same origin"
    );
    assert!(
        !index.contains(">Catalog<"),
        "header must not duplicate the brand with a Catalog link"
    );

    let search_page = std::fs::read_to_string(out.join("search/index.html")).unwrap();
    assert!(search_page.contains("Search"));
    assert!(search_page.contains("id=\"all-packages\""));
    assert!(search_page.contains("id=\"search-count\""));
    assert!(search_page.contains("id=\"search-empty\""));
    for pkg in ["foo", "bar", "dev"] {
        assert!(
            search_page.contains(&format!("data-package=\"{pkg}\"")),
            "search page misses {pkg}"
        );
    }
    let css = std::fs::read_to_string(out.join("assets/site.css")).unwrap();
    assert!(
        css.contains("[hidden]"),
        "hidden cards must not be overridden by display:flex"
    );

    let data = std::fs::read_to_string(out.join("data/search.json")).unwrap();
    let list: serde_json::Value = serde_json::from_str(&data).unwrap();
    let items = list.as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert!(items.iter().any(|p| p["name"] == "foo"));
    assert!(items
        .iter()
        .any(|p| p["categories"][0] == "demo" && p["href"] == "p/foo/"));
}

#[test]
fn search_works_without_runtime_and_without_js_files_without_flag() {
    let (out, code) = build(false, false);
    assert_eq!(code, 0);
    assert!(!out.join("assets/site.js").exists());
    assert!(!out.join("data/search.json").exists());
    assert!(!out.join("search/index.html").exists());
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(!index.contains("id=\"search\""));
    assert!(index.contains("script-src 'none'"));
}
