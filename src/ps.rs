//! `appspec ps` — Apptainer instances and related host processes.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::process::Command;

#[derive(Debug)]
struct Proc {
    pid: u32,
    elapsed_secs: u64,
    command: String,
}

pub fn run(json_out: bool, with_processes: bool) -> Result<i32> {
    if !which("apptainer") {
        bail!("apptainer not found in PATH");
    }

    let instances = instance_list(json_out)?;
    let procs = if with_processes {
        Some(host_processes()?)
    } else {
        None
    };

    if json_out {
        let value = if with_processes {
            let instances = instances.unwrap_or(Value::Array(vec![]));
            let mut obj = match instances {
                Value::Object(map) if map.contains_key("instances") => map,
                other => {
                    let mut map = serde_json::Map::new();
                    map.insert("instances".into(), other);
                    map
                }
            };
            obj.insert(
                "processes".into(),
                Value::Array(
                    procs
                        .unwrap_or_default()
                        .into_iter()
                        .map(|p| {
                            json!({
                                "pid": p.pid,
                                "elapsed_seconds": p.elapsed_secs,
                                "command": p.command,
                            })
                        })
                        .collect(),
                ),
            );
            Value::Object(obj)
        } else {
            instances.unwrap_or(Value::Array(vec![]))
        };
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(0);
    }

    if let Some(Value::String(s)) = instances {
        // Plain mode asks apptainer for the human table, not JSON.
        print!("{s}");
        if !s.ends_with('\n') {
            println!();
        }
    }

    if let Some(procs) = procs {
        if !procs.is_empty() {
            println!();
            println!("{:<8} {:<14} COMMAND", "PID", "ELAPSED");
            for p in procs {
                println!(
                    "{:<8} {:<14} {}",
                    p.pid,
                    human_elapsed(p.elapsed_secs),
                    p.command
                );
            }
        } else {
            println!();
            println!("no apptainer processes found");
        }
    }
    Ok(0)
}

/// Returns JSON when `as_json` is true, otherwise the raw table as a string.
fn instance_list(as_json: bool) -> Result<Option<Value>> {
    let mut cmd = Command::new("apptainer");
    cmd.args(["instance", "list"]);
    if as_json {
        cmd.arg("--json");
    }
    let out = cmd.output().context("running `apptainer instance list`")?;
    if !out.status.success() {
        bail!(
            "`apptainer instance list` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    if as_json {
        let v: Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&out.stdout).into_owned()));
        Ok(Some(v))
    } else {
        Ok(Some(Value::String(
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )))
    }
}

fn host_processes() -> Result<Vec<Proc>> {
    if !which("ps") {
        bail!("`ps` not found in PATH");
    }
    let out = Command::new("ps")
        .args(["-eo", "pid=,etimes=,args="])
        .output()
        .context("running ps")?;
    if !out.status.success() {
        bail!(
            "`ps` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let mut procs = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((pid, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let rest = rest.trim_start();
        let Some((etimes, cmd)) = rest.split_once(char::is_whitespace) else {
            continue;
        };
        let lower = cmd.to_ascii_lowercase();
        if !lower.contains("apptainer") && !lower.contains("singularity") {
            continue;
        }
        // Do not show our own one-shot query.
        if lower.contains("instance list") {
            continue;
        }
        let Ok(pid) = pid.parse() else { continue };
        let Ok(elapsed_secs) = etimes.parse() else {
            continue;
        };
        procs.push(Proc {
            pid,
            elapsed_secs,
            command: cmd.trim().to_string(),
        });
    }
    procs.sort_by_key(|p| p.elapsed_secs);
    Ok(procs)
}

fn human_elapsed(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    let s = secs % 60;
    if d > 0 {
        format!("{d}d {h:02}:{m:02}:{s:02}")
    } else {
        format!("{h:02}:{m:02}:{s:02}")
    }
}

fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}
