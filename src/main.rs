mod config;
mod maintenance;
mod routes;

use axum::{
    Router,
    http::{HeaderName, HeaderValue},
};
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;
use std::time::Duration;
use tower_http::{set_header::SetResponseHeaderLayer, timeout::TimeoutLayer, trace::TraceLayer};
use url::Url;
use webauthn_rs::prelude::*;

/// `wishlist healthcheck` lets the slim container image report health without
/// shipping curl: it asks the running server's liveness endpoint.
fn healthcheck() -> std::process::ExitCode {
    use std::io::{Read, Write};
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".to_owned());
    let timeout = Duration::from_secs(3);
    let address = format!("127.0.0.1:{port}");
    let Ok(address) = address.parse() else {
        return std::process::ExitCode::FAILURE;
    };
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&address, timeout) else {
        return std::process::ExitCode::FAILURE;
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let request =
        format!("GET /health/live HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    let mut response = String::new();
    if stream.write_all(request.as_bytes()).is_err()
        || stream.read_to_string(&mut response).is_err()
        || !response.starts_with("HTTP/1.1 200")
    {
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck();
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "wishlist=info,tower_http=info".into()),
        )
        .init();

    let settings = config::Settings::load()?;
    let pool = PgPoolOptions::new()
        .max_connections(settings.database_max_connections)
        .connect(&settings.database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    maintenance::purge_expired(&pool).await?;
    maintenance::spawn_purge_task(pool.clone());

    let origin = Url::parse(&settings.rp_origin)?;
    config::Settings::validate_origin(&origin)?;
    tokio::fs::create_dir_all(&settings.image_storage_path).await?;
    let webauthn = WebauthnBuilder::new(&settings.rp_id, &origin)?
        .rp_name("Wishlist")
        .build()?;
    let app = Router::new()
        .merge(routes::router(
            pool,
            webauthn,
            settings.image_storage_path.into(),
            settings.trust_proxy,
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("content-security-policy"),
            HeaderValue::from_static("default-src 'self'; img-src 'self' blob:; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("referrer-policy"),
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-frame-options"),
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("cache-control"),
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("permissions-policy"),
            HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
        ))
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(60),
        ))
        // Never log request paths: wishlist and password-grant identifiers are in URLs.
        .layer(TraceLayer::new_for_http().make_span_with(
            |request: &axum::http::Request<_>| {
                tracing::info_span!(
                    "http.request",
                    method = %request.method(),
                    version = ?request.version()
                )
            },
        ));

    let address = SocketAddr::from(([0, 0, 0, 0], settings.port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "Wishlist listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

/// Docker and Compose stop containers with SIGTERM, which a PID 1 process
/// ignores unless it installs a handler.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
