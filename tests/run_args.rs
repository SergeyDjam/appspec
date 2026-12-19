mod common;

use assert_cmd::Command;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn appspec() -> Command {
    Command::cargo_bin("appspec").expect("appspec binary built")
}

fn write_mock_apptainer(bin: &Path, _log: &Path) {
    fs::create_dir_all(bin).unwrap();
    let script = bin.join("apptainer");
    fs::write(
        &script,
        "#!/bin/sh\n\
         printf '%s\\n' \"$*\" >> \"$MOCK_LOG\"\n\
         if [ \"$1\" = instance ] && [ \"$2\" = list ]; then\n\
           printf 'INSTANCE NAME\\n'\n\
           exit 0\n\
         fi\n\
         if [ \"$1\" = exec ]; then\n\
           cat >/dev/null\n\
         fi\n\
         exit 0\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut m = fs::metadata(&script).unwrap().permissions();
        m.set_mode(0o755);
        fs::set_permissions(&script, m).unwrap();
    }
}

fn path_with(bin: &Path) -> String {
    format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

fn write_spec(path: &Path, name: &str, runtime: &str) {
    let body = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n\
         [build]\nbase = \"alpine:3.24\"\ntemplate = \"static\"\n\n\
         [runtime]\n{runtime}\n"
    );
    fs::write(path, body).unwrap();
    fs::write(path.parent().unwrap().join(format!("{name}.sif")), b"fake").unwrap();
}

#[test]
fn run_cli_spec_forwards_args_after_double_dash() {
    let tmp = TempDir::new().unwrap();
    let bin = tmp.path().join("bin");
    let log = tmp.path().join("apptainer.log");
    write_mock_apptainer(&bin, &log);
    let spec = tmp.path().join("appspec-cli.appspec");
    write_spec(
        &spec,
        "appspec-cli",
        "mode = \"cli\"\ncommand = \"/usr/local/bin/appspec\"",
    );

    appspec()
        .env("PATH", path_with(&bin))
        .env("MOCK_LOG", &log)
        .current_dir(tmp.path())
        .args([
            "run",
            "./appspec-cli.appspec",
            "--",
            "--version",
            "-h",
            "some arg",
        ])
        .assert()
        .success();

    let calls = fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains("/usr/local/bin/appspec --version -h some arg"),
        "args not forwarded to CLI command:\n{calls}"
    );
}

#[test]
fn run_instance_spec_forwards_args_to_entry() {
    let tmp = TempDir::new().unwrap();
    let bin = tmp.path().join("bin");
    let log = tmp.path().join("apptainer.log");
    write_mock_apptainer(&bin, &log);
    let spec = tmp.path().join("demo.appspec");
    write_spec(
        &spec,
        "demo",
        "entry = 'exec /bin/echo \"$@\"'\nsetup = \"true\"",
    );

    appspec()
        .env("PATH", path_with(&bin))
        .env("MOCK_LOG", &log)
        .current_dir(tmp.path())
        .args(["run", "./demo.appspec", "--", "--flag", "value"])
        .assert()
        .success();

    let calls = fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains("/bin/sh -s -- --flag value"),
        "args not passed into instance shell:\n{calls}"
    );
}

#[test]
fn run_installed_package_forwards_args() {
    let tmp = TempDir::new().unwrap();
    let data = tmp.path().join("data");
    let reg = data.join("appspec/installed");
    fs::create_dir_all(&reg).unwrap();
    let log = tmp.path().join("launcher.log");
    let launcher = tmp.path().join("demo-launcher");
    fs::write(
        &launcher,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" > \"$MOCK_LOG\"\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut m = fs::metadata(&launcher).unwrap().permissions();
        m.set_mode(0o755);
        fs::set_permissions(&launcher, m).unwrap();
    }
    fs::write(
        reg.join("demo.json"),
        format!(
            r#"{{"name":"demo","kind":"bundle","version":"0.1.0-1","launcher":"{}","installed_at":"2026-01-01T00:00:00Z"}}"#,
            launcher.display()
        ),
    )
    .unwrap();

    appspec()
        .env("XDG_DATA_HOME", &data)
        .env("MOCK_LOG", &log)
        .args(["run", "demo", "--", "--version", "x"])
        .assert()
        .success();

    let got = fs::read_to_string(&log).unwrap();
    assert!(
        got.contains("--version x"),
        "installed launcher args lost: {got}"
    );
}

#[test]
fn run_rejects_args_without_double_dash() {
    let tmp = TempDir::new().unwrap();
    let spec = tmp.path().join("demo.appspec");
    write_spec(&spec, "demo", "mode = \"cli\"\ncommand = \"/bin/true\"");

    appspec()
        .current_dir(tmp.path())
        .args(["run", "./demo.appspec", "--version"])
        .assert()
        .failure();
}
