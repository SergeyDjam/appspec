use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

fn appspec() -> Command {
    Command::cargo_bin("appspec").expect("appspec binary built")
}

#[test]
fn help_lists_all_commands() {
    let mut cmd = appspec();
    cmd.arg("--help");
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("gen"))
        .stdout(predicate::str::contains("build"))
        .stdout(predicate::str::contains("run"))
        .stdout(predicate::str::contains("stop"))
        .stdout(predicate::str::contains("all"))
        .stdout(predicate::str::contains("clean"))
        .stdout(predicate::str::contains("ps"))
        .stdout(predicate::str::contains("cache"))
        .stdout(predicate::str::contains("mcp"))
        .stdout(predicate::str::contains("site"))
        .stdout(predicate::str::contains("install"))
        .stdout(predicate::str::contains("bundle"));
}

#[test]
fn gen_errors_on_missing_spec() {
    let mut cmd = appspec();
    cmd.args(["gen", "/tmp/nonexistent-987654321.appspec"]);
    cmd.assert().failure();
}

#[test]
fn gen_rejects_spec_without_package_or_bundle() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("empty.appspec");
    fs::write(&spec, "[nothing]\nfoo = 1\n").unwrap();

    let mut cmd = appspec();
    cmd.args(["gen", spec.to_str().unwrap()]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("ни [package], ни [bundle]"));
}

#[test]
fn gen_rejects_spec_with_both() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("both.appspec");
    fs::write(
        &spec,
        "[package]\nname = \"x\"\nversion = \"1\"\n\n[bundle]\nname = \"x\"\n",
    )
    .unwrap();

    let mut cmd = appspec();
    cmd.args(["gen", spec.to_str().unwrap()]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("и [bundle], и [package]"));
}

#[test]
fn gen_produces_dockerfile_and_launcher() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("demo.appspec");
    fs::write(
        &spec,
        r#"
[package]
name    = "demo"
version = "0.0.1"

[build]
base     = "alpine:3.21"
template = "alpine"

[build.apt]
extra = ["ca-certificates"]

[build.collect]
binary = "/usr/bin/demo"

[build.scratch]
workdir = "/work"
cmd     = ["/usr/bin/demo", "--version"]

[runtime]
mode    = "cli"
command = "/usr/bin/demo"
"#,
    )
    .unwrap();

    let mut cmd = appspec();
    cmd.args(["gen", spec.to_str().unwrap()]);
    cmd.assert().success();

    let df = dir.path().join("Dockerfile.demo");
    let sh = dir.path().join("run.demo.sh");

    assert!(df.is_file(), "Dockerfile.demo missing");
    assert!(sh.is_file(), "run.demo.sh missing");

    let df_text = fs::read_to_string(&df).unwrap();
    // base либо квалифицирован (docker.io/library/alpine:3.21),
    // либо короткий (alpine:3.21). Оба допустимы: qualify_base_image()
    // опционален, Docker принимает короткие имена.
    let has_base = df_text.contains("FROM docker.io/library/alpine:3.21")
        || df_text.contains("FROM alpine:3.21");
    assert!(has_base, "expected alpine base, got:\n{df_text}");
    assert!(
        df_text.contains("apk --root /bundle"),
        "expected apk --root, got:\n{df_text}"
    );

    let sh_text = fs::read_to_string(&sh).unwrap();
    assert!(sh_text.contains("exec apptainer exec"));
    assert!(sh_text.contains("--containall"));
    assert!(sh_text.contains("/usr/bin/demo"));
}

#[test]
fn gen_applies_macros() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("macros.appspec");
    fs::write(
        &spec,
        r#"
[package]
name    = "web"
version = "1"
bin     = "nginx"

[build]
base     = "alpine:3.21"
template = "alpine"

[build.apt]
extra = ["%{bin}", "ca-certificates"]

[build.collect]
binary = "%{_sbindir}/%{bin}"

[build.scratch]
workdir = "/srv"
cmd     = ["%{_sbindir}/%{bin}", "-g", "daemon off;"]

[runtime]
sif_file = "web.sif"
"#,
    )
    .unwrap();

    let mut cmd = appspec();
    cmd.args(["gen", spec.to_str().unwrap()]);
    cmd.assert().success();

    let df_text = fs::read_to_string(dir.path().join("Dockerfile.web")).unwrap();
    assert!(df_text.contains("nginx"));
    assert!(df_text.contains("/usr/sbin/nginx"));
    assert!(!df_text.contains("%{bin}"));
    assert!(!df_text.contains("%{_sbindir}"));
}

#[test]
fn gen_handles_deb_template_with_source() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("deb.appspec");
    fs::write(
        &spec,
        r#"
[package]
name    = "foo"
version = "1.0"

[build]
base     = "debian:trixie"
template = "deb"

[build.source]
type = "deb"
url  = "https://example.invalid/foo_{version}_amd64.deb"

[build.collect]
binary = "/usr/bin/foo"

[build.scratch]
cmd = ["/usr/bin/foo"]

[runtime]
"#,
    )
    .unwrap();

    let mut cmd = appspec();
    cmd.args(["gen", spec.to_str().unwrap()]);
    cmd.assert().success();

    let df_text = fs::read_to_string(dir.path().join("Dockerfile.foo")).unwrap();
    assert!(
        df_text.contains("foo_1.0_amd64.deb"),
        "expected version-substituted URL, got:\n{df_text}"
    );
    assert!(df_text.contains("apt-get satisfy"));
    assert!(df_text.contains("magicpak"));
}

#[test]
fn bundle_check_reports_missing_source() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("bundle.appspec");
    fs::write(
        &spec,
        r#"
[bundle]
name = "demo"
base = { spec = "./missing.appspec" }
"#,
    )
    .unwrap();

    let mut cmd = appspec();
    cmd.args(["bundle", "check", spec.to_str().unwrap()]);
    cmd.assert().code(2);
}

#[test]
fn bundle_rejects_both_package_and_bundle() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("bad.appspec");
    fs::write(
        &spec,
        "[package]\nname=\"x\"\nversion=\"1\"\n\n[bundle]\nname=\"y\"\n",
    )
    .unwrap();

    let mut cmd = appspec();
    cmd.args(["bundle", "check", spec.to_str().unwrap()]);
    cmd.assert().failure();
}

#[test]
fn build_is_unified_for_bundles() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("bundle.appspec");
    fs::write(
        &spec,
        r#"
[bundle]
name = "unified"

[bundle.base]
sif   = "./base.sif"
entry = "exec /bin/true"
"#,
    )
    .unwrap();
    fs::write(dir.path().join("base.sif"), b"fake-sif-bytes").unwrap();
    let out = dir.path().join("custom-launcher.sh");

    let mut cmd = appspec();
    cmd.args([
        "build",
        spec.to_str().unwrap(),
        "--no-build",
        "--output",
        out.to_str().unwrap(),
    ]);
    cmd.assert().success();
    let launcher = fs::read_to_string(&out).unwrap();
    assert!(launcher.contains("Auto-generated by appspec build"));
}

#[test]
fn build_rejects_bundle_flags_for_package_spec() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("app.appspec");
    fs::write(&spec, "[package]\nname = \"app\"\nversion = \"1.0\"\n").unwrap();

    let mut cmd = appspec();
    cmd.args(["build", spec.to_str().unwrap(), "--no-build"]);
    cmd.assert()
        .failure()
        .stderr(predicate::str::contains("только к bundle-спекам"));
}

#[test]
fn run_regenerates_launcher_after_spec_change() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("demo.appspec");
    let write_spec = |entry: &str| {
        fs::write(
            &spec,
            format!(
                r#"
[package]
name = "demo"
version = "0.0.1"

[build]
base = "alpine:3.21"
template = "alpine"

[runtime]
sif_file = "demo.sif"
entry = "exec echo {entry}"
"#
            ),
        )
        .unwrap();
    };
    write_spec("old-version");
    fs::write(dir.path().join("demo.sif"), b"fake-sif").unwrap();

    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let apptainer = bin.join("apptainer");
    fs::write(&apptainer, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&apptainer, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    appspec()
        .env("PATH", &path)
        .args(["run", spec.to_str().unwrap()])
        .assert()
        .success();
    let launcher = dir.path().join("run.demo.sh");
    assert!(fs::read_to_string(&launcher)
        .unwrap()
        .contains("exec echo old-version"));

    write_spec("new-version");
    appspec()
        .env("PATH", &path)
        .args(["run", spec.to_str().unwrap()])
        .assert()
        .success();
    let launcher = fs::read_to_string(&launcher).unwrap();
    assert!(
        launcher.contains("exec echo new-version"),
        "stale launcher was reused:\n{launcher}"
    );
    assert!(!launcher.contains("exec echo old-version"));
}

#[test]
fn run_build_skips_fresh_sif() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("demo.appspec");
    fs::write(
        &spec,
        r#"
[package]
name = "demo"
version = "0.0.1"

[build]
base = "alpine:3.21"
template = "alpine"

[runtime]
sif_file = "demo.sif"
entry = "exec echo hi"
"#,
    )
    .unwrap();

    appspec()
        .args(["gen", spec.to_str().unwrap()])
        .assert()
        .success();
    std::thread::sleep(Duration::from_millis(1100));
    fs::write(dir.path().join("demo.sif"), b"fake-sif").unwrap();

    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let apptainer = bin.join("apptainer");
    fs::write(&apptainer, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&apptainer, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    appspec()
        .env("PATH", &path)
        .args(["run", spec.to_str().unwrap(), "--build"])
        .assert()
        .success();
}

#[test]
fn electron_template_is_minimal_and_keeps_app_resources() {
    let dir = TempDir::new().unwrap();
    let spec = dir.path().join("electron.appspec");
    fs::write(
        &spec,
        r#"
[package]
name = "demo-electron"
version = "1.0.0"

[build]
base = "debian:bookworm"
template = "electron"

[build.source]
type = "deb"
url = "https://example.invalid/demo_%{version}_amd64.deb"

[build.collect]
binary = "/opt/Demo/demo"
includes = ["/opt/Demo", "/usr/bin/dbus-daemon"]

[build.scratch]
workdir = "/config/home"
cmd = ["/opt/Demo/demo", "--no-sandbox", "--disable-dev-shm-usage"]
"#,
    )
    .unwrap();

    appspec()
        .args(["gen", spec.to_str().unwrap()])
        .assert()
        .success();

    let df = fs::read_to_string(dir.path().join("Dockerfile.demo-electron")).unwrap();
    assert!(df.contains(r#"Template: "electron""#));
    assert!(df.contains("libnss3"));
    assert!(df.contains("libgbm1"));
    assert!(df.contains("dpkg-deb -x /tmp/pkg.deb /stage"));
    assert!(df.contains("COPY --from=builder /stage/ /"));
    assert!(df.contains(r#""--disable-dev-shm-usage""#));
    // The final image must not copy the whole builder rootfs.
    assert!(!df.contains("COPY --from=builder / /"));
    assert!(!df.contains("COPY --from=builder /bundle /"));
}

#[test]
fn mcp_wrapper_dispatches_to_appspec_mcp() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().unwrap();
    let fake = dir.path().join("appspec-mcp");
    fs::write(&fake, "#!/bin/sh\nprintf 'mcp-args:%s\\n' \"$*\"\n").unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();

    appspec()
        .env("APPSPEC_MCP_BIN", &fake)
        .args(["mcp", "--config", "x.toml", "--check-config"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "mcp-args:--config x.toml --check-config",
        ));
}

#[test]
fn ps_lists_apptainer_instances() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let apptainer = bin.join("apptainer");
    fs::write(
        &apptainer,
        r#"#!/bin/sh
if [ "$1" = "instance" ] && [ "$2" = "list" ]; then
    if [ "$3" = "--json" ]; then
        echo '{"instances":[{"name":"demo","pid":42}]}'
    else
        printf 'INSTANCE NAME PID IP IMAGE\n'
        printf 'demo 42 - /tmp/demo.sif\n'
    fi
    exit 0
fi
exit 1
"#,
    )
    .unwrap();
    fs::set_permissions(&apptainer, fs::Permissions::from_mode(0o755)).unwrap();

    let ps = bin.join("ps");
    fs::write(
        &ps,
        "#!/bin/sh\nprintf '123 42 apptainer exec /tmp/demo.sif /bin/true\\n'\nprintf '124 5 /bin/sh /tmp/other\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&ps, fs::Permissions::from_mode(0o755)).unwrap();

    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    appspec()
        .env("PATH", &path)
        .arg("ps")
        .assert()
        .success()
        .stdout(predicate::str::contains("demo"))
        .stdout(predicate::str::contains("INSTANCE"));

    appspec()
        .env("PATH", &path)
        .args(["ps", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"instances\""));

    appspec()
        .env("PATH", &path)
        .args(["ps", "--processes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("apptainer exec"))
        .stdout(predicate::str::contains("123"));

    appspec()
        .env("PATH", &path)
        .args(["ps", "--json", "--processes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"processes\""))
        .stdout(predicate::str::contains("\"pid\": 123"));
}

#[test]
fn cache_ls_and_clean_cover_run_bundles_and_icons() {
    let dir = TempDir::new().unwrap();
    let cache = dir.path().join("cache");
    let data = dir.path().join("data");
    fs::create_dir_all(cache.join("appspec/run/demo")).unwrap();
    fs::create_dir_all(cache.join("appspec/bundles/b1/sandboxes")).unwrap();
    fs::create_dir_all(cache.join("appspec/icons")).unwrap();
    fs::create_dir_all(data.join("appspec/bundles/b1")).unwrap();
    fs::write(cache.join("appspec/run/demo/launcher"), b"hello").unwrap();
    fs::write(
        cache.join("appspec/bundles/b1/sandboxes/file"),
        b"0123456789",
    )
    .unwrap();
    fs::write(cache.join("appspec/icons/demo.svg"), b"<svg/>").unwrap();
    fs::write(data.join("appspec/bundles/b1/state"), b"keep").unwrap();

    let envs = [
        ("XDG_CACHE_HOME", cache.as_path()),
        ("XDG_DATA_HOME", data.as_path()),
        ("HOME", dir.path()),
    ];

    let mut cmd = appspec();
    cmd.args(["cache", "ls"]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("run"))
        .stdout(predicate::str::contains("bundles"))
        .stdout(predicate::str::contains("icons"))
        .stdout(predicate::str::contains("total:"));

    let mut cmd = appspec();
    cmd.args(["cache", "clean", "--kind", "run", "--dry-run"]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.assert().success();
    assert!(cache.join("appspec/run/demo/launcher").is_file());

    let mut cmd = appspec();
    cmd.args(["cache", "clean", "--kind", "run"]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.assert().success();
    assert!(!cache.join("appspec/run").exists());
    assert!(cache.join("appspec/bundles/b1/sandboxes/file").is_file());
    assert!(cache.join("appspec/icons/demo.svg").is_file());

    let mut cmd = appspec();
    cmd.args(["cache", "clean", "--force"]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.assert().success();
    assert!(!cache.join("appspec/bundles").exists());
    assert!(!cache.join("appspec/icons").exists());
    // Persistent bundle state must survive cache cleaning.
    assert!(data.join("appspec/bundles/b1/state").is_file());
}

#[test]
fn cache_clean_filters_by_age_name_and_size() {
    use std::time::Duration;

    let dir = TempDir::new().unwrap();
    let cache = dir.path().join("cache");
    let root = cache.join("appspec/run");
    fs::create_dir_all(&root).unwrap();

    fs::write(root.join("old-big"), vec![b'x'; 200]).unwrap();
    fs::write(root.join("old-small"), b"x").unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    fs::write(root.join("new-big"), vec![b'y'; 200]).unwrap();

    let mut cmd = appspec();
    cmd.env("XDG_CACHE_HOME", &cache)
        .env("HOME", dir.path())
        .args([
            "cache",
            "clean",
            "--kind",
            "run",
            "--older-than",
            "1s",
            "--dry-run",
        ]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("old-big"))
        .stdout(predicate::str::contains("old-small"))
        .stdout(predicate::str::contains("new-big").not());

    let mut cmd = appspec();
    cmd.env("XDG_CACHE_HOME", &cache)
        .env("HOME", dir.path())
        .args(["cache", "clean", "--kind", "run", "--older-than", "1s"]);
    cmd.assert().success();
    assert!(!root.join("old-big").exists());
    assert!(!root.join("old-small").exists());
    assert!(root.join("new-big").exists());

    fs::write(root.join("keep-me"), b"keep").unwrap();
    fs::write(root.join("drop-me"), b"drop").unwrap();
    let mut cmd = appspec();
    cmd.env("XDG_CACHE_HOME", &cache)
        .env("HOME", dir.path())
        .args(["cache", "clean", "--kind", "run", "--name", "drop"]);
    cmd.assert().success();
    assert!(!root.join("drop-me").exists());
    assert!(root.join("keep-me").exists());

    fs::write(root.join("big"), vec![b'z'; 500]).unwrap();
    fs::write(root.join("small"), b"z").unwrap();
    let mut cmd = appspec();
    cmd.env("XDG_CACHE_HOME", &cache)
        .env("HOME", dir.path())
        .args(["cache", "clean", "--kind", "run", "--min-size", "100"]);
    cmd.assert().success();
    assert!(!root.join("big").exists());
    assert!(root.join("small").exists());
}

#[test]
fn scheme_install_and_uninstall_write_desktop_handler() {
    let dir = TempDir::new().unwrap();
    let data = dir.path().join("data");

    let mut cmd = appspec();
    cmd.env("XDG_DATA_HOME", &data).args(["scheme", "install"]);
    cmd.assert()
        .success()
        .stderr(predicate::str::contains("installed"));

    let desktop = data.join("applications/appspec-uri-handler.desktop");
    assert!(desktop.is_file());
    let text = fs::read_to_string(&desktop).unwrap();
    assert!(text.contains("MimeType=x-scheme-handler/appspec;"));
    assert!(text.contains(" run %u"));

    appspec()
        .env("XDG_DATA_HOME", &data)
        .args(["scheme", "status"])
        .assert()
        .success()
        .stdout(predicate::str::contains("installed"));

    appspec()
        .env("XDG_DATA_HOME", &data)
        .args(["scheme", "uninstall"])
        .assert()
        .success();
    assert!(!desktop.exists());
}

#[test]
fn run_appspec_uri_fetches_sif_and_runs() {
    use base64::Engine as _;
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new().unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let data = dir.path().join("data");
    fs::create_dir_all(&data).unwrap();

    let spec_text = r#"
[package]
name = "uri-demo"
version = "1.0.0"

[build]
base = "alpine:3.21"
template = "alpine"

[runtime]
sif_file = "uri-demo.sif"
entry = "exec echo uri"
"#;
    let labels = serde_json::json!({
        "data": {"attributes": {"labels": {
            "org.appspec.spec.content.base64":
                base64::engine::general_purpose::STANDARD.encode(spec_text.as_bytes()),
            "org.appspec.package.name": "uri-demo",
            "org.appspec.package.version": "1.0.0"
        }}}
    });
    let labels_path = dir.path().join("labels.json");
    fs::write(&labels_path, serde_json::to_vec(&labels).unwrap()).unwrap();
    let fake_sif = dir.path().join("fake.sif");
    fs::write(&fake_sif, b"uri sif bytes").unwrap();

    let ipfs = bin.join("ipfs");
    fs::write(
        &ipfs,
        format!(
            "#!/bin/sh\nprintf '%s' \"$(cat '{}')\"\n",
            fake_sif.display()
        ),
    )
    .unwrap();
    let apptainer = bin.join("apptainer");
    fs::write(
        &apptainer,
        format!(
            "#!/bin/sh\nif [ \"$1\" = inspect ]; then cat '{}'; exit 0; fi\nexit 0\n",
            labels_path.display()
        ),
    )
    .unwrap();
    for p in [&ipfs, &apptainer] {
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut cmd = appspec();
    cmd.env("PATH", &path)
        .env("XDG_CACHE_HOME", data.join("cache"))
        .env("APPSPEC_IPFS", &ipfs)
        .env("APPSPEC_APPTAINER", &apptainer)
        .args(["run", "appspec://bafkreitesturi"]);
    cmd.assert().success();
}
