//! appspec-mcp — MCP server over the `appspec` CLI.
//!
//! Layering (see `openspec/changes/add-appspec-mcp/design.md`):
//! - `config`   — one TOML config, discovery, precedence, validation;
//! - `backend`  — `AppspecBackend` trait (`CliBackend`, test mock);
//! - `policy`   — write/confirm/path gates shared by every entry point;
//! - `server`   — rmcp tools/resources/prompts;
//! - `transport`— stdio and Streamable HTTP.

pub mod agent;
pub mod backend;
pub mod config;
pub mod error;
pub mod jobs;
pub mod lib_backend;
pub mod ollama;
pub mod policy;
pub mod server;
pub mod skills;
pub mod spec_tools;
pub mod transport;

pub use config::Config;
pub use error::{AppError, AppResult};
