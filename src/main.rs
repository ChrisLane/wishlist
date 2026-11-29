mod config;
mod routes;

use axum::{
    Router,
    http::{HeaderName, HeaderValue},
};
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;
use tower_http::{set_header::SetResponseHeaderLayer, trace::TraceLayer};
use url::Url;
use webauthn_rs::prelude::*;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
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
    sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
        .execute(&pool)
        .await?;
    sqlx::query(
        "DELETE FROM webauthn_challenges WHERE expires_at <= now() OR consumed_at IS NOT NULL",
    )
    .execute(&pool)
    .await?;
    sqlx::query("DELETE FROM wishlist_access_sessions WHERE expires_at <= now()")
        .execute(&pool)
        .await?;

    let origin = Url::parse(&settings.rp_origin)?;
    tokio::fs::create_dir_all(&settings.image_storage_path).await?;
    let webauthn = WebauthnBuilder::new(&settings.rp_id, &origin)?
        .rp_name("Wishlist")
        .build()?;
    let app = Router::new()
        .merge(routes::router(
            pool,
            webauthn,
            settings.image_storage_path.into(),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("content-security-policy"),
            HeaderValue::from_static("default-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'"),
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
        // Never log request paths: bearer claim-management secrets are in URLs.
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
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    Ok(())
}
