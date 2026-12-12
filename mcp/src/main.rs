//! appspec-mcp — MCP server over appspec. Конфиг читается один раз.

use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;

use appspec_mcp::backend::CliBackend;
use appspec_mcp::config::{Config, LoadOptions};
use appspec_mcp::server::{AppState, AppspecMcpServer};

#[derive(Parser, Debug)]
#[command(
    name = "appspec-mcp",
    version,
    about = "MCP server for appspec: typed tools, config, Ollama, skills, agent mode"
)]
struct Cli {
    /// Путь к конфигу (иначе APPSPEC_MCP_CONFIG / XDG / /etc).
    #[arg(long, env = "APPSPEC_MCP_CONFIG")]
    config: Option<PathBuf>,

    #[arg(long)]
    http_host: Option<String>,

    #[arg(long)]
    http_port: Option<u16>,

    /// Повторите для нескольких транспортов: --transport stdio --transport http.
    #[arg(long = "transport")]
    transports: Vec<String>,

    #[arg(long)]
    enable_write: Option<bool>,

    #[arg(long)]
    log_level: Option<String>,

    /// Напечатать санитизированный конфиг (без секретов) и выйти.
    #[arg(long)]
    check_config: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    let opts = LoadOptions {
        path: cli.config,
        http_host: cli.http_host,
        http_port: cli.http_port,
        transports: cli.transports,
        enable_write: cli.enable_write,
        log_level: cli.log_level,
    };

    let config = Config::load(&opts)?;
    if cli.check_config {
        println!(
            "{}",
            serde_json::to_string_pretty(&config.sanitized())
                .map_err(|e| format!("serializing config: {e}"))?
        );
        return Ok(());
    }
    init_tracing(&config);

    if config.appspec.backend == "lib" {
        tracing::info!(
            "appspec.backend = \"lib\": spec_parse/spec_validate use the appspec \
             library; other operations still use the CLI adapter"
        );
    }

    let backend = Arc::new(CliBackend::from_config(&config));
    let state = Arc::new(AppState::new(Arc::new(config), backend));

    tracing::info!(
        transports = ?state.config.mcp.transports,
        config = ?state.config.config_path,
        "starting appspec-mcp"
    );

    let mut tasks = Vec::new();
    if state.config.has_transport("stdio") {
        use rmcp::ServiceExt;
        let service = AppspecMcpServer::new(state.clone())
            .serve(rmcp::transport::stdio())
            .await?;
        tasks.push(tokio::spawn(async move { service.waiting().await }));
    }
    if state.config.has_transport("http") {
        appspec_mcp::transport::serve_http(state.clone()).await?;
    }
    if tasks.is_empty() {
        return Err("no transport configured".into());
    }
    for task in tasks {
        let _ = task.await;
    }
    Ok(())
}

fn init_tracing(config: &Config) {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(config.mcp.log_level.clone()));
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_target(false)
        .with_env_filter(filter)
        .try_init();
}
