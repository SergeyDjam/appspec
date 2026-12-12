//! Фоновые задания для длинных build/bundle операций.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent::{now, redact};
use crate::backend::CommandOutput;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Running,
    Completed,
    Failed,
}

impl JobStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub tool: String,
    pub args: Value,
    pub status: JobStatus,
    pub started: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stdout: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stderr: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Job {
    pub fn new(tool: &str, args: &Value) -> Self {
        let now = now();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Self {
            id: format!("job-{}-{now}-{nanos}", std::process::id()),
            tool: tool.to_string(),
            args: redact(args),
            status: JobStatus::Running,
            started: now,
            finished: None,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            error: None,
        }
    }

    pub fn path(dir: &Path, id: &str) -> PathBuf {
        dir.join(format!("{id}.json"))
    }

    pub fn save(&self, dir: &Path) -> AppResult<()> {
        std::fs::create_dir_all(dir)?;
        let path = Self::path(dir, &self.id);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load(dir: &Path, id: &str) -> AppResult<Self> {
        let path = Self::path(dir, id);
        let text = std::fs::read_to_string(&path)
            .map_err(|_| AppError::BadRequest(format!("job not found: {id}")))?;
        serde_json::from_str(&text)
            .map_err(|e| AppError::BadRequest(format!("invalid job state {id}: {e}")))
    }

    pub fn finish(&mut self, out: CommandOutput) {
        self.finished = Some(now());
        self.exit_code = Some(out.code);
        self.stdout = out.stdout;
        self.stderr = out.stderr;
        self.status = if out.code == 0 {
            JobStatus::Completed
        } else {
            JobStatus::Failed
        };
    }

    pub fn fail(&mut self, error: impl Into<String>) {
        self.finished = Some(now());
        self.error = Some(error.into());
        self.status = JobStatus::Failed;
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({"id": self.id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_roundtrip_and_finish() {
        let dir = tempfile::tempdir().unwrap();
        let job = Job::new("build_run", &json!({"token": "x", "spec": "a"}));
        assert_eq!(job.args["token"], "***");
        job.save(dir.path()).unwrap();
        let mut loaded = Job::load(dir.path(), &job.id).unwrap();
        assert_eq!(loaded.status, JobStatus::Running);
        loaded.finish(CommandOutput::success("ok"));
        assert_eq!(loaded.status, JobStatus::Completed);
        loaded.save(dir.path()).unwrap();
        assert_eq!(
            Job::load(dir.path(), &job.id).unwrap().status,
            JobStatus::Completed
        );
    }
}
