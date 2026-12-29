mod common;

use std::path::Path;

use appspec::site::cli::{BuildArgs, Command, InitArgs};
use common::{fixture_repo, TempDir};

fn run(cmd: Command) -> i32 {
    appspec::site::run(cmd).unwrap()
}

fn init_args(source: &str, out: &Path) -> InitArgs {
    InitArgs {
        source: source.to_string(),
        out: Some(out.to_path_buf()),
        refresh: "60m".to_string(),
        ipns_gateway: None,
        lang: None,
        force: false,
        json: true,
    }
}

fn runtime_build(root: &Path, out: &Path) -> i32 {
    let args = BuildArgs {
        root: Some(root.to_path_buf()),
        out: Some(out.to_path_buf()),
        json: true,
        ..Default::default()
    };
    run(Command::Build(args))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn runtime_generates_assets_card_actions_and_csp() {
    let out = TempDir::new("rt-full");
    assert_eq!(runtime_build(&fixture_repo(), &out.path), 0);

    assert!(out.join("assets/runtime.js").is_file());

    let index = read(&out.join("index.html"));
    assert!(index.contains("data-runtime-refresh=\"3600000\"")); // 60m
    assert!(index.contains("data-runtime-kind=\"local\""));
    assert!(index.contains("assets/runtime.js"));
    assert!(index.contains("script-src 'self'"));
    assert!(index.contains("connect-src 'self'"));
    assert!(index.contains("data-package=\"foo\""));
    assert!(index.contains("data-field=\"title\""));
    assert!(index.contains("data-field=\"versions\">2</span>"));
    assert!(index.contains("data-field=\"releases\">2</span>"));
    assert!(index.contains("appspec://bafkrei-foo-110"));
    assert!(index.contains("appspec://bafkrei-foo-110?=install"));
    assert!(index.contains("data-runtime-install-label=\"Install\""));
    let js = read(&out.join("assets/runtime.js"));
    assert!(js.contains("?=install"));
    assert!(js.contains("runtimeInstallLabel"));
    assert!(index.contains("Source"));
    assert!(!index.contains("appspec install"));
    assert!(!index.contains("appspec run"));
    // The runtime reconciles every catalog grid, including packages added
    // after the SSG build.
    assert!(index.contains("data-runtime-grid=\"new\""));
    assert!(index.contains("data-runtime-grid=\"updated\""));
    assert!(index.contains("data-runtime-grid=\"all\""));
    assert!(index.contains("id=\"card-template\""));

    let all_page = read(&out.join("page/1/index.html"));
    // Paginated all-list keeps its static featured/rank order; new packages
    // are surfaced by the New/Updated sections and the search page.
    assert!(!all_page.contains("data-runtime-grid"));
    assert!(all_page.contains("id=\"card-template\""));

    let new_page = read(&out.join("new/index.html"));
    assert!(new_page.contains("data-runtime-grid=\"new\""));

    let updated_page = read(&out.join("updated/index.html"));
    assert!(updated_page.contains("data-runtime-grid=\"updated\""));

    let pkg = read(&out.join("p/foo/index.html"));
    assert!(pkg.contains("data-package-page=\"foo\""));
    assert!(pkg.contains("appspec://bafkrei-foo-110"));
    assert!(pkg.contains("appspec://bafkrei-foo-110?=install"));
    assert!(pkg.contains("appspec://bafkrei-foo-19"));
    assert!(pkg.contains("data-runtime-versions=\"older\"") || pkg.contains("data-runtime-older"));
    assert!(pkg.contains("data-field=\"version\""));
    assert!(pkg.contains("data-field=\"version-badge\""));
    assert!(pkg.contains("data-field=\"sha256\""));
    assert!(pkg.contains("data-runtime-versions=\"recent\""));
    assert!(!pkg.contains("appspec install"));
    assert!(!pkg.contains("appspec run"));
}

#[test]
fn no_runtime_is_pure_ssg() {
    let out = TempDir::new("rt-off");
    let args = BuildArgs {
        root: Some(fixture_repo()),
        out: Some(out.path.clone()),
        json: true,
        no_runtime: true,
        ..Default::default()
    };
    assert_eq!(run(Command::Build(args)), 0);

    assert!(!out.join("assets/runtime.js").exists());
    let index = read(&out.join("index.html"));
    assert!(!index.contains("assets/runtime.js"));
    assert!(!index.contains("data-runtime-"));
    assert!(index.contains("script-src 'none'"));
    assert!(!index.contains("<script src="));
}

#[test]
fn service_worker_is_opt_in() {
    let dir = TempDir::new("rt-sw");
    let cfg = dir.join("site.toml");
    std::fs::write(&cfg, "[runtime]\nenabled = true\nservice_worker = true\n").unwrap();
    let out = TempDir::new("rt-sw-out");
    let args = BuildArgs {
        config: Some(cfg),
        root: Some(fixture_repo()),
        out: Some(out.path.clone()),
        json: true,
        ..Default::default()
    };
    assert_eq!(run(Command::Build(args)), 0);

    assert!(out.join("assets/sw.js").is_file());
    let index = read(&out.join("index.html"));
    assert!(index.contains("data-runtime-sw=\"assets/sw.js\""));
    assert!(index.contains("id=\"runtime-update\""));

    let plain = TempDir::new("rt-sw-plain");
    assert_eq!(runtime_build(&fixture_repo(), &plain.path), 0);
    assert!(!plain.join("assets/sw.js").exists());
    assert!(!read(&plain.join("index.html")).contains("data-runtime-sw"));
}

#[test]
fn init_scaffold_is_buildable_and_idempotent() {
    let dir = TempDir::new("init-scaffold");
    let site = dir.join("site");
    let source = fixture_repo().display().to_string();

    assert_eq!(run(Command::Init(init_args(&source, &site))), 0);
    let toml = read(&site.join("site.toml"));
    assert!(toml.contains("kind = \"local\""));
    assert!(toml.contains("refresh = \"60m\""));
    assert!(site.join("templates/site/base.html.j2").is_file());
    assert!(site.join("i18n/en.toml").is_file());
    assert!(site.join(".nojekyll").is_file());
    assert!(site.join("catalog").is_dir());

    // Second run refuses to overwrite without --force.
    assert_eq!(run(Command::Init(init_args(&source, &site))), 1);
    let mut force = init_args(&source, &site);
    force.force = true;
    assert_eq!(run(Command::Init(force)), 0);

    let build_out = dir.join("public");
    let build = BuildArgs {
        config: Some(site.join("site.toml")),
        root: Some(fixture_repo()),
        out: Some(build_out.clone()),
        no_runtime: true,
        json: true,
        ..Default::default()
    };
    assert_eq!(run(Command::Build(build.clone())), 0);
    assert!(build_out.join("index.html").is_file());

    let check = BuildArgs {
        check: false,
        ..build
    };
    assert_eq!(run(Command::Check(check)), 0);
}

#[test]
fn init_http_and_ipns_settings_and_validation() {
    let dir = TempDir::new("init-sources");

    let http = dir.join("http");
    let mut args = init_args("http://repo.example.org", &http);
    args.refresh = "2h".to_string();
    assert_eq!(run(Command::Init(args)), 0);
    let toml = read(&http.join("site.toml"));
    assert!(toml.contains("kind = \"http\""));
    assert!(toml.contains("url = \"http://repo.example.org\""));
    assert!(toml.contains("refresh = \"2h\""));

    let ipns = dir.join("ipns");
    let mut args = init_args("ipns://k51test", &ipns);
    args.ipns_gateway = Some("http://127.0.0.1:8080,https://dweb.link".to_string());
    assert_eq!(run(Command::Init(args)), 0);
    let toml = read(&ipns.join("site.toml"));
    assert!(toml.contains("kind = \"ipns\""));
    assert!(toml.contains("ipns = \"k51test\""));
    assert!(toml.contains("ipns_gateway = \"http://127.0.0.1:8080,https://dweb.link\""));

    let ipfs = dir.join("ipfs");
    let mut args = init_args("ipfs://bafkreitest", &ipfs);
    args.ipns_gateway = Some("https://ipfs.io".to_string());
    assert_eq!(run(Command::Init(args)), 0);
    let toml = read(&ipfs.join("site.toml"));
    assert!(toml.contains("kind = \"ipfs\""));
    assert!(toml.contains("ipfs = \"bafkreitest\""));
    assert!(toml.contains("ipns_gateway = \"https://ipfs.io\""));

    let bad = dir.join("bad");
    assert_eq!(run(Command::Init(init_args("ftp://example.org", &bad))), 2);
    assert!(!bad.join("site.toml").exists());
}
