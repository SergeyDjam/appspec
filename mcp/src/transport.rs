//! Транспорты: stdio (по умолчанию) и Streamable HTTP.

use std::sync::Arc;

use crate::server::AppState;

pub async fn run_stdio(state: Arc<AppState>) -> Result<(), Box<dyn std::error::Error>> {
    use rmcp::ServiceExt;
    use std::io::IsTerminal;

    if std::io::stdin().is_terminal() {
        eprintln!(
            "appspec-mcp: stdio transport is waiting for an MCP client on stdin; \
             add \"http\" to mcp.transports to listen on a port"
        );
    }
    let service = crate::server::AppspecMcpServer::new(state)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}

pub async fn serve_http(state: Arc<AppState>) -> Result<(), Box<dyn std::error::Error>> {
    use axum::response::IntoResponse;
    use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
    use rmcp::transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService,
    };

    let factory_state = state.clone();
    let service = StreamableHttpService::new(
        move || Ok(crate::server::AppspecMcpServer::new(factory_state.clone())),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default(),
    );

    let expected_token = state.config.bearer_token();
    if expected_token.is_none() && state.config.mcp.http_host != "127.0.0.1" {
        eprintln!(
            "appspec-mcp: WARNING: HTTP transport is bound to {} without a bearer token",
            state.config.mcp.http_host
        );
    }
    let auth = axum::middleware::from_fn(
        move |req: axum::extract::Request, next: axum::middleware::Next| {
            let expected = expected_token.clone();
            async move {
                if let Some(expected) = expected {
                    let supplied = req
                        .headers()
                        .get(axum::http::header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.strip_prefix("Bearer "))
                        .unwrap_or("");
                    if supplied != expected {
                        return axum::http::StatusCode::UNAUTHORIZED.into_response();
                    }
                }
                next.run(req).await
            }
        },
    );

    let path = state.config.mcp.http_path.clone();
    let protected = axum::Router::new()
        .route(&path, axum::routing::any_service(service))
        // route_layer: не защищаем fallback/404, только сам /mcp.
        .route_layer(auth);
    // `/health` намеренно без Bearer-токена.
    let app = axum::Router::new()
        .merge(protected)
        .route("/health", axum::routing::get(health));

    let addr = format!(
        "{}:{}",
        state.config.mcp.http_host, state.config.mcp.http_port
    );
    tracing::info!(
        "appspec-mcp HTTP transport listening on http://{}{} (health: /health)",
        addr,
        path
    );
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({
        "status": "ok",
        "name": "appspec-mcp",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}
