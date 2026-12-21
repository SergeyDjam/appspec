//! Sharing packages obtained from the IPFS network via local kubo:
//! consent flags, pin + provider announce, manual `repo share`, CID mismatch.

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn appspec() -> Command {
    Command::cargo_bin("appspec").expect("appspec built")
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

struct IpfsMock {
    _tmp: TempDir,
    bin: PathBuf,
    log: PathBuf,
    cat_dir: PathBuf,
}

impl IpfsMock {
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let bin = tmp.path().join("ipfs");
        let log = tmp.path().join("ipfs.log");
        let cat_dir = tmp.path().join("cat");
        fs::create_dir_all(&cat_dir).unwrap();
        let script = r#"#!/bin/sh
set -eu
log="${MOCK_IPFS_LOG:-/dev/null}"
printf '%s\n' "$*" >> "$log"
case "$1" in
  add)
    echo "${MOCK_IPFS_ADD_CID:-bafkreishareblob}"
    ;;
  cat)
    if [ -f "$MOCK_IPFS_CAT_DIR/$2" ]; then cat "$MOCK_IPFS_CAT_DIR/$2"; exit 0; fi
    echo "mock ipfs: no content for $2" >&2; exit 1 ;;
  block)
    if [ "$2" = "stat" ]; then
      case " ${MOCK_IPFS_LOCAL_BLOCKS:-} " in
        *" $3 "*) exit 0 ;;
      esac
      exit 1
    fi
    exit 1 ;;
  pin)
    if [ "$2" = "add" ]; then
      [ -n "${MOCK_IPFS_PIN_FAIL:-}" ] && { echo "pin failed" >&2; exit 1; }
      exit 0
    fi
    exit 0 ;;
  routing)
    if [ "$2" = "provide" ]; then
      [ -n "${MOCK_IPFS_PROVIDE_FAIL:-}" ] && { echo "provide failed" >&2; exit 1; }
      exit 0
    fi
    echo "mock ipfs: unknown routing $2" >&2; exit 1 ;;
  name)
    if [ "$2" = "resolve" ]; then echo "/ipfs/${MOCK_IPFS_INDEX_CID:-bafkreiidx}"; exit 0; fi
    exit 1 ;;
  *) echo "mock ipfs: unexpected $*" >&2; exit 1 ;;
esac
"#;
        fs::write(&bin, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut m = fs::metadata(&bin).unwrap().permissions();
            m.set_mode(0o755);
            fs::set_permissions(&bin, m).unwrap();
        }
        fs::write(&log, b"").unwrap();
        Self {
            _tmp: tmp,
            bin,
            log,
            cat_dir,
        }
    }

    fn cmd(&self) -> Command {
        let mut c = appspec();
        c.env("APPSPEC_IPFS", &self.bin)
            .env("MOCK_IPFS_LOG", &self.log)
            .env("MOCK_IPFS_CAT_DIR", &self.cat_dir)
            .env("APPSPEC_IPNS_CACHE_TTL", "0")
            .env_remove("APPSPEC_IPFS_BACKEND")
            .env_remove("APPSPEC_IPFS_STORE")
            .env_remove("APPSPEC_IPNS_GATEWAY")
            .env_remove("APPSPEC_IPFS_GATEWAY")
            .env_remove("APPSPEC_IPFS_SHARE");
        c
    }

    fn place_cat(&self, cid: &str, bytes: &[u8]) {
        fs::write(self.cat_dir.join(cid), bytes).unwrap();
    }

    fn log(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }

    fn clear_log(&self) {
        fs::write(&self.log, b"").unwrap();
    }
}

fn init_repo(mock: &IpfsMock, root: &Path) {
    mock.cmd()
        .args([
            "repo",
            "init",
            root.to_str().unwrap(),
            "--name",
            "test/share",
        ])
        .assert()
        .success();
}

fn prepare_network_package(mock: &IpfsMock, blob_cid: &str) -> (Vec<u8>, String) {
    let blob = b"shareable-sif".to_vec();
    let sha = sha256_hex(&blob);
    let spec = b"# spec\n";
    let spec_sha = sha256_hex(spec);
    let idx = serde_json::json!({
        "schema": 1,
        "repo": "test/share",
        "updated": "2026-12-20T00:00:00Z",
        "generator": "appspec test",
        "signature": "",
        "packages": {
            "demo": {
                "summary": "share demo",
                "license": "MIT",
                "versions": {
                    "0.0.1-1": {
                        "epoch": 0,
                        "version": "0.0.1",
                        "release": "1",
                        "arch": "amd64",
                        "sif_sha256": sha,
                        "sif_size": blob.len(),
                        "spec_sha256": spec_sha,
                        "spec_size": spec.len(),
                        "built_at": "2026-12-20T00:00:00Z",
                        "generator": "appspec test",
                        "tags": [],
                        "requires": [],
                        "provides": [],
                        "ipfs_cid": blob_cid
                    }
                }
            }
        }
    });
    mock.place_cat(
        "bafkreiidx",
        serde_json::to_string(&idx).unwrap().as_bytes(),
    );
    mock.place_cat(blob_cid, &blob);
    (blob, sha)
}

fn pull_args(root: &str) -> Vec<&str> {
    vec![
        "repo",
        "pull",
        "demo:0.0.1-1",
        "--from",
        "ipfs://bafkreiidx",
        "--root",
        root,
        "--allow-unsigned",
    ]
}

#[test]
fn pull_from_ipfs_shares_with_flag() {
    let mock = IpfsMock::new();
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    init_repo(&mock, &root);
    let (_blob, sha) = prepare_network_package(&mock, "bafkreishareblob");

    mock.cmd()
        .env("MOCK_IPFS_ADD_CID", "bafkreishareblob")
        .args(pull_args(root.to_str().unwrap()))
        .arg("--share-ipfs")
        .assert()
        .success()
        .stderr(predicate::str::contains("shared: demo:0.0.1-1 via IPFS"))
        .stderr(predicate::str::contains("pinned 2, provided 2"));

    let log = mock.log();
    assert!(log.contains("cat bafkreiidx"), "log:\n{log}");
    assert!(
        log.contains("pin add bafkreiidx"),
        "received index CID must be pinned:\n{log}"
    );
    assert!(log.contains("add --pin=true"), "share must add+pin:\n{log}");
    assert!(
        log.contains("routing provide bafkreiidx"),
        "received index CID must be provided:\n{log}"
    );
    assert!(
        log.contains("routing provide bafkreishareblob"),
        "share must announce provider:\n{log}"
    );
    assert!(root
        .join("blobs/sha256")
        .join(&sha[..2])
        .join(&sha[2..])
        .is_file());
}

#[test]
fn pull_from_ipfs_does_not_share_without_consent() {
    let mock = IpfsMock::new();
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    init_repo(&mock, &root);
    prepare_network_package(&mock, "bafkreishareblob");

    // Non-TTY + default Ask => no prompt and no sharing.
    mock.cmd()
        .args(pull_args(root.to_str().unwrap()))
        .assert()
        .success()
        .stderr(predicate::str::contains("shared:").not());
    let log = mock.log();
    assert!(!log.contains("routing provide"), "log:\n{log}");
    assert!(!log.contains("add --pin=true"), "log:\n{log}");

    // --no-share-ipfs overrides APPSPEC_IPFS_SHARE=yes.
    mock.clear_log();
    let tmp2 = TempDir::new().unwrap();
    let root2 = tmp2.path().join("repo");
    init_repo(&mock, &root2);
    mock.cmd()
        .env("APPSPEC_IPFS_SHARE", "yes")
        .args(pull_args(root2.to_str().unwrap()))
        .arg("--no-share-ipfs")
        .assert()
        .success()
        .stderr(predicate::str::contains("shared:").not());
    assert!(!mock.log().contains("routing provide"));
}

#[test]
fn env_consent_and_manual_repo_share() {
    let mock = IpfsMock::new();
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    init_repo(&mock, &root);
    prepare_network_package(&mock, "bafkreishareblob");

    // Manual share after a normal (unshared) pull.
    mock.cmd()
        .args(pull_args(root.to_str().unwrap()))
        .assert()
        .success();
    mock.clear_log();
    mock.cmd()
        .env("MOCK_IPFS_ADD_CID", "bafkreishareblob")
        .args([
            "repo",
            "share",
            "demo:0.0.1-1",
            "--root",
            root.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("shared: demo:0.0.1-1"));
    let log = mock.log();
    assert!(log.contains("add --pin=true"), "log:\n{log}");
    assert!(
        log.contains("routing provide bafkreishareblob"),
        "log:\n{log}"
    );

    // Env consent works for non-TTY pull.
    let tmp2 = TempDir::new().unwrap();
    let root2 = tmp2.path().join("repo");
    init_repo(&mock, &root2);
    mock.clear_log();
    mock.cmd()
        .env("MOCK_IPFS_ADD_CID", "bafkreishareblob")
        .env("APPSPEC_IPFS_SHARE", "yes")
        .args(pull_args(root2.to_str().unwrap()))
        .assert()
        .success()
        .stderr(predicate::str::contains("shared: demo:0.0.1-1"));
}

#[test]
fn existing_local_kubo_block_is_pinned_and_provided() {
    let mock = IpfsMock::new();
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    init_repo(&mock, &root);
    prepare_network_package(&mock, "bafkreishareblob");

    mock.cmd()
        .env("MOCK_IPFS_LOCAL_BLOCKS", "bafkreishareblob")
        .args(pull_args(root.to_str().unwrap()))
        .arg("--share-ipfs")
        .assert()
        .success()
        .stderr(predicate::str::contains("shared: demo:0.0.1-1"));
    let log = mock.log();
    assert!(
        log.contains("pin add bafkreishareblob"),
        "existing block must be pinned instead of re-added:\n{log}"
    );
    assert!(
        log.contains("routing provide bafkreishareblob"),
        "log:\n{log}"
    );
}

#[test]
fn cid_mismatch_refuses_to_share() {
    let mock = IpfsMock::new();
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    init_repo(&mock, &root);
    prepare_network_package(&mock, "bafkreishareblob");

    mock.cmd()
        .env("MOCK_IPFS_ADD_CID", "bafkreidifferent")
        .args(pull_args(root.to_str().unwrap()))
        .arg("--share-ipfs")
        .assert()
        .failure()
        .stderr(predicate::str::contains("CID mismatch"));
    assert!(
        !mock.log().contains("routing provide"),
        "must not announce anything on CID mismatch:\n{}",
        mock.log()
    );
}

fn write_client_config(path: &Path, share_line: &str) {
    let text = format!("schema = 1\n{}\n", share_line);
    fs::write(path, text).unwrap();
}

fn pull_with_client_config(
    mock: &IpfsMock,
    root: &Path,
    config: &Path,
    extra_env: &[(&str, &str)],
    extra_args: &[&str],
) -> assert_cmd::assert::Assert {
    let mut cmd = mock.cmd();
    cmd.env("MOCK_IPFS_ADD_CID", "bafkreishareblob")
        .env("APPSPEC_REPO_CLIENT_CONFIG", config);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    cmd.args([
        "repo",
        "pull",
        "demo:0.0.1-1",
        "--from",
        "ipfs://bafkreiidx",
        "--root",
        root.to_str().unwrap(),
        "--allow-unsigned",
    ])
    .args(extra_args)
    .assert()
}

#[test]
fn client_config_share_modes_on_off_true_false_and_env_precedence() {
    let mock = IpfsMock::new();
    let tmp = TempDir::new().unwrap();
    prepare_network_package(&mock, "bafkreishareblob");

    // share = "on": seeds index + package blob without flags/env.
    let root_on = tmp.path().join("repo-on");
    let cfg_on = tmp.path().join("on.toml");
    init_repo(&mock, &root_on);
    write_client_config(&cfg_on, "share = \"on\"");
    pull_with_client_config(&mock, &root_on, &cfg_on, &[], &[])
        .success()
        .stderr(predicate::str::contains("pinned 2, provided 2"));
    let log = mock.log();
    assert!(log.contains("routing provide bafkreiidx"), "log:\n{log}");
    assert!(
        log.contains("routing provide bafkreishareblob"),
        "log:\n{log}"
    );

    // share = true (TOML bool) behaves like on.
    let root_true = tmp.path().join("repo-true");
    let cfg_true = tmp.path().join("true.toml");
    init_repo(&mock, &root_true);
    write_client_config(&cfg_true, "share = true");
    mock.clear_log();
    pull_with_client_config(&mock, &root_true, &cfg_true, &[], &[])
        .success()
        .stderr(predicate::str::contains("shared: demo:0.0.1-1"));

    // share = false => no sharing.
    let root_false = tmp.path().join("repo-false");
    let cfg_false = tmp.path().join("false.toml");
    init_repo(&mock, &root_false);
    write_client_config(&cfg_false, "share = false");
    mock.clear_log();
    pull_with_client_config(&mock, &root_false, &cfg_false, &[], &[])
        .success()
        .stderr(predicate::str::contains("shared:").not());
    assert!(!mock.log().contains("routing provide"));

    // env off overrides config share = on.
    let root_env = tmp.path().join("repo-env");
    let cfg_env = tmp.path().join("env.toml");
    init_repo(&mock, &root_env);
    write_client_config(&cfg_env, "share = true");
    mock.clear_log();
    pull_with_client_config(
        &mock,
        &root_env,
        &cfg_env,
        &[("APPSPEC_IPFS_SHARE", "off")],
        &[],
    )
    .success()
    .stderr(predicate::str::contains("shared:").not());
    assert!(!mock.log().contains("routing provide"));

    // Explicit --share-ipfs overrides config share = false.
    let root_flag = tmp.path().join("repo-flag");
    let cfg_flag = tmp.path().join("flag.toml");
    init_repo(&mock, &root_flag);
    write_client_config(&cfg_flag, "share = \"false\"");
    mock.clear_log();
    pull_with_client_config(&mock, &root_flag, &cfg_flag, &[], &["--share-ipfs"])
        .success()
        .stderr(predicate::str::contains("shared: demo:0.0.1-1"));
}

#[test]
fn client_read_commands_seed_received_index_and_blocks() {
    let mock = IpfsMock::new();
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    init_repo(&mock, &root);
    prepare_network_package(&mock, "bafkreishareblob");
    let cfg = tmp.path().join("repos.toml");
    write_client_config(&cfg, "share = \"on\"");

    // ls fetches only index -> seed index CID.
    let out = mock
        .cmd()
        .env("APPSPEC_REPO_CLIENT_CONFIG", &cfg)
        .args(["repo", "ls", "--repo", "ipfs://bafkreiidx", "--json"])
        .assert()
        .success()
        .stderr(predicate::str::contains("seeded:"))
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert!(v.get("demo").is_some());
    let log = mock.log();
    assert!(log.contains("pin add bafkreiidx"), "log:\n{log}");
    assert!(log.contains("routing provide bafkreiidx"), "log:\n{log}");

    // show --sif fetches index + blob -> both received CIDs are seeded.
    mock.clear_log();
    let sif_out = tmp.path().join("demo.sif");
    mock.cmd()
        .env("APPSPEC_REPO_CLIENT_CONFIG", &cfg)
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            "ipfs://bafkreiidx",
            "--sif",
            sif_out.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("seeded:"))
        .stderr(predicate::str::contains("bafkreishareblob"));
    let log = mock.log();
    assert!(log.contains("pin add bafkreiidx"), "log:\n{log}");
    assert!(
        log.contains("pin add bafkreishareblob"),
        "show must seed fetched blob:\n{log}"
    );
    assert!(
        log.contains("routing provide bafkreishareblob"),
        "log:\n{log}"
    );
}
