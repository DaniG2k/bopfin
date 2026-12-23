//! Router assembly and process lifecycle.

use std::{io::ErrorKind, net::SocketAddr, pin::pin, sync::Arc, time::Duration};

use anyhow::Context;
use axum::{
    Router,
    extract::{ConnectInfo, Request, State},
    middleware,
    response::IntoResponse,
};
use hyper::body::Incoming;
use hyper_util::{
    rt::{TokioExecutor, TokioIo, TokioTimer},
    server::{conn::auto, graceful::GracefulShutdown},
    service::TowerToHyperService,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore},
};
use tower::ServiceExt;
use tower_http::{catch_panic::CatchPanicLayer, trace::TraceLayer};

use crate::{
    airplay, api, auth,
    error::ApiError,
    jellyfin,
    state::{AppState, Config},
    web,
};

/// How long open connections may linger after a shutdown was requested.
const DRAIN: Duration = Duration::from_secs(5);
/// Connections served at once, so that a flood of them cannot exhaust file descriptors.
const MAX_CONNECTIONS: usize = 1024;
/// A client that has not sent all headers of a request by then is cut off, so that slow
/// ones cannot tie up connections (slowloris).
pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);

pub fn router(app: AppState) -> Router {
    let jellyfin = jellyfin::router(&app);
    // Whatever is not Bopfin's own API: Jellyfin's, whose paths have no fixed spelling and so
    // cannot be routes here, or the web interface.
    let fallback = async move |State(app): State<AppState>, mut request: Request| {
        if jellyfin::claim(&mut request) {
            jellyfin.oneshot(request).await.into_response()
        } else {
            web::serve(State(app), request.uri().clone(), request.headers().clone()).await.into_response()
        }
    };
    Router::new()
        .nest("/api/v1", api::router(&app))
        .fallback(fallback)
        .with_state(app)
        .layer(CatchPanicLayer::custom(|_| {
            ApiError::from(anyhow::anyhow!("a request handler panicked")).into_response()
        }))
        .layer(middleware::from_fn(auth::security_headers))
        .layer(TraceLayer::new_for_http().make_span_with(|request: &Request| {
            let uri = redact(request.uri().path_and_query().map_or("", |uri| uri.as_str()));
            tracing::debug_span!("request", method = %request.method(), %uri, version = ?request.version())
        }))
}

/// A path with its query as it may appear in logs: without anything that gives access.
fn redact(uri: &str) -> String {
    jellyfin::auth::redact(&airplay::redact(uri)).into_owned()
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

    let router = router(app.clone());
    let mut builder = auto::Builder::new(TokioExecutor::new());
    builder.http1().timer(TokioTimer::new()).header_read_timeout(HEADER_READ_TIMEOUT);
    builder.http2().timer(TokioTimer::new());
    let graceful = GracefulShutdown::new();
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut shutdown = pin!(shutdown);
    loop {
        let (stream, remote, slot) = tokio::select! {
            () = &mut shutdown => break,
            accepted = accept(&listener, &slots) => accepted,
        };
        // What `ConnectInfo<SocketAddr>` extracts, as with `into_make_service_with_connect_info`.
        let service = router.clone().map_request(move |mut request: Request<Incoming>| {
            request.extensions_mut().insert(ConnectInfo(remote));
            request
        });
        let connection =
            builder.serve_connection_with_upgrades(TokioIo::new(stream), TowerToHyperService::new(service));
        let connection = graceful.watch(connection.into_owned());
        tokio::spawn(async move {
            if let Err(err) = connection.await {
                tracing::trace!("connection from {remote} failed: {err}");
            }
            drop(slot);
        });
    }
    drop(listener);

    tracing::info!("shutting down");
    tokio::select! {
        () = graceful.shutdown() => {}
        // Players hold connections open for hours; do not wait for them.
        () = tokio::time::sleep(DRAIN) => {}
    }
    app.scan.cancel();
    supervisor.abort();
    app.transcoder.shutdown().await;
    tokio::task::spawn_blocking(move || app.db.optimize()).await?;
    Ok(())
}

/// The next connection, once fewer than [`MAX_CONNECTIONS`] are open. Until then, new ones
/// wait in the listen backlog.
async fn accept(listener: &TcpListener, slots: &Arc<Semaphore>) -> (TcpStream, SocketAddr, OwnedSemaphorePermit) {
    let slot = slots.clone().acquire_owned().await.expect("the semaphore is never closed");
    loop {
        match listener.accept().await {
            Ok((stream, remote)) => {
                let _ = stream.set_nodelay(true);
                return (stream, remote, slot);
            }
            // The client gave up before it was accepted.
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::ConnectionAborted | ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset
                ) => {}
            // Such as running out of file descriptors: retrying at once would spin.
            Err(err) => {
                tracing::error!("cannot accept connections: {err}");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_do_not_end_up_in_logs() {
        for (uri, want) in [
            ("/Items?api_key=secret&Limit=1", "/Items?api_key=[redacted]&Limit=1"),
            ("/Videos/1/stream?Static=true&ApiKey=secret", "/Videos/1/stream?Static=true&ApiKey=[redacted]"),
            ("/api/v1/movies?TOKEN=secret", "/api/v1/movies?TOKEN=[redacted]"),
            ("/api/v1/stream/airplay/secret/index.m3u8?token=secret", "/api/v1/stream/airplay/[redacted]/index.m3u8"),
            ("/api/v1/movies?search=token", "/api/v1/movies?search=token"),
        ] {
            assert_eq!(redact(uri), want);
        }
    }
}
