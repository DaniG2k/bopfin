//! Router assembly and process lifecycle.

use std::{net::SocketAddr, time::Duration};

use anyhow::Context;
use axum::{Router, middleware};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tower_http::{
    catch_panic::CatchPanicLayer,
    trace::{DefaultMakeSpan, TraceLayer},
};
use tracing::Level;

use crate::{
    api, auth,
    error::ApiError,
    state::{AppState, Config},
    web,
};

/// How long open connections may linger after a shutdown was requested.
const DRAIN: Duration = Duration::from_secs(5);

pub fn router(app: AppState) -> Router {
    Router::new()
        .nest("/api/v1", api::router(&app))
        .fallback(web::serve)
        .with_state(app)
        .layer(CatchPanicLayer::custom(|_| {
            use axum::response::IntoResponse;
            ApiError::from(anyhow::anyhow!("a request handler panicked")).into_response()
        }))
        .layer(middleware::from_fn(auth::security_headers))
        .layer(TraceLayer::new_for_http().make_span_with(DefaultMakeSpan::new().level(Level::DEBUG)))
}

pub async fn run(config: Config) -> anyhow::Result<()> {
    let address = config.address();
    let app = tokio::task::spawn_blocking(move || AppState::new(config)).await??;
    let listener = TcpListener::bind(&address).await.with_context(|| format!("cannot listen on {address}"))?;
    tracing::info!("Bopfin {} listening on http://{}", crate::VERSION, listener.local_addr()?);
    if web::is_fallback() && app.config.web_dir.is_none() {
        tracing::warn!("this binary was built without the web interface");
    }
    serve(app, listener, shutdown_signal()).await
}

/// Serves until `shutdown` resolves, then stops encoders and the scanner.
pub async fn serve(
    app: AppState,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let supervisor = tokio::spawn({
        let app = app.clone();
        async move { app.transcoder.supervise().await }
    });
    if app.ffmpeg.available {
        let app = app.clone();
        std::thread::spawn(move || app.hw_accel());
    }

    let stopping = CancellationToken::new();
    let signal = stopping.clone();
    let service = router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let server = axum::serve(listener, service).with_graceful_shutdown(async move {
        shutdown.await;
        signal.cancel();
    });
    let drained = async {
        stopping.cancelled().await;
        // Players hold connections open for hours; do not wait for them.
        tokio::time::sleep(DRAIN).await;
    };
    let result = tokio::select! {
        result = server => result,
        () = drained => Ok(()),
    };

    tracing::info!("shutting down");
    app.scan.cancel();
    supervisor.abort();
    app.transcoder.shutdown().await;
    tokio::task::spawn_blocking(move || app.db.optimize()).await?;
    Ok(result?)
}

async fn shutdown_signal() {
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}
