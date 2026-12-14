mod common;

use std::path::Path;

use appspec::site::cli::{BuildArgs, Command};
use common::{fixture_repo, TempDir};

fn build(root: &Path, out: &Path, no_feeds: bool) -> i32 {
    let args = BuildArgs {
        root: Some(root.to_path_buf()),
        out: Some(out.to_path_buf()),
        no_runtime: true,
        no_feeds,
        json: true,
        base_url: Some("https://example.org/app".into()),
        ..Default::default()
    };
    appspec::site::run(Command::Build(args)).unwrap()
}

#[test]
fn rss_and_atom_feeds_are_written_per_locale() {
    let out = TempDir::new("feed");
    assert_eq!(build(&fixture_repo(), &out.path, false), 0);

    let rss = std::fs::read_to_string(out.path.join("feed.xml")).unwrap();
    assert!(rss.contains("<rss version=\"2.0\""));
    assert!(rss.contains("<item>"));
    assert!(rss.contains("<language>en</language>"));
    assert!(rss.contains("https://example.org/app/p/"));

    let atom = std::fs::read_to_string(out.path.join("atom.xml")).unwrap();
    assert!(atom.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
    assert!(atom.contains("<entry>"));
    assert!(atom.contains("urn:appspec:package:"));

    assert!(out.path.join("ru/feed.xml").is_file());
    assert!(out.path.join("ru/atom.xml").is_file());

    let index = std::fs::read_to_string(out.path.join("index.html")).unwrap();
    assert!(index.contains("application/rss+xml"));
    assert!(index.contains("application/atom+xml"));
    assert_eq!(index.matches("class=\"feed-link\"").count(), 1);
    assert!(index.contains("href=\"feed.xml\""));
    assert!(index.contains("title=\"RSS / Atom\""));
}

#[test]
fn no_feeds_disables_feed_files() {
    let out = TempDir::new("no-feed");
    assert_eq!(build(&fixture_repo(), &out.path, true), 0);
    assert!(!out.path.join("feed.xml").exists());
    assert!(!out.path.join("atom.xml").exists());
}
