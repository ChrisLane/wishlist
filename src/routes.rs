use argon2::{
    Argon2,
    password_hash::{
        PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
        rand_core::OsRng as PasswordOsRng,
    },
};
use askama::Template;
use axum::{
    Form, Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts, Multipart, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, request::Parts},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use iso_currency::Currency;
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{
    collections::{HashMap, VecDeque},
    convert::Infallible,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tower_http::services::ServeDir;
use uuid::Uuid;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, DiscoverableKey, Passkey, PasskeyAuthentication,
    PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential,
};

#[derive(Template)]
#[template(path = "index.html")]
struct HomeTemplate;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    webauthn: webauthn_rs::Webauthn,
    image_storage_path: PathBuf,
    rate_limiter: Arc<RateLimiter>,
}

#[derive(Default)]
struct RateLimiter {
    attempts: Mutex<HashMap<String, VecDeque<Instant>>>,
}

struct ClientAddress(Option<SocketAddr>);

impl<S: Send + Sync> FromRequestParts<S> for ClientAddress {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(
            parts
                .extensions
                .get::<axum::extract::ConnectInfo<SocketAddr>>()
                .map(|info| info.0),
        ))
    }
}

impl RateLimiter {
    fn allow(&self, key: String, limit: usize, window: Duration) -> bool {
        let Ok(mut attempts) = self.attempts.lock() else {
            return false;
        };
        let now = Instant::now();
        if attempts.len() > 10_000 {
            attempts.retain(|_, recent| {
                while recent
                    .front()
                    .is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(3600))
                {
                    recent.pop_front();
                }
                !recent.is_empty()
            });
        }
        if attempts.len() > 50_000 {
            return false;
        }
        let recent = attempts.entry(key).or_default();
        while recent
            .front()
            .is_some_and(|at| now.duration_since(*at) >= window)
        {
            recent.pop_front();
        }
        if recent.len() >= limit {
            return false;
        }
        recent.push_back(now);
        true
    }
}

#[derive(askama::Template)]
#[template(path = "public_wishlist.html")]
struct PublicWishlistTemplate {
    title: String,
    description: String,
    likes: String,
    dislikes: String,
    owner_name: String,
    items: Vec<PublicItem>,
    public_id: String,
    error: String,
    owner_view: bool,
    my_claims: Vec<SavedClaim>,
    released: bool,
    claim_saved: bool,
}

struct SavedClaim {
    id: Uuid,
    item_name: String,
    quantity: i32,
}

#[derive(askama::Template)]
#[template(path = "claim_manage.html")]
struct ClaimManageTemplate {
    item_name: String,
    quantity: i32,
    token: String,
}

#[derive(Template)]
#[template(path = "claim_inactive.html")]
struct InactiveClaimTemplate {
    public_id: String,
}

#[derive(Template)]
#[template(path = "wishlist_password.html")]
struct WishlistPasswordTemplate {
    title: String,
    owner_name: String,
    public_id: String,
    error: String,
}

struct PublicItem {
    id: Uuid,
    name: String,
    description: String,
    requested: i32,
    remaining: Option<i32>,
    unlimited: bool,
    renewal_months: Option<i32>,
    product_url: Option<String>,
    price_display: Option<String>,
    image_url: Option<String>,
}

#[derive(Deserialize)]
struct ClaimForm {
    item_id: Uuid,
    quantity: i32,
}

pub fn router(
    pool: PgPool,
    webauthn: webauthn_rs::Webauthn,
    image_storage_path: PathBuf,
) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/register", get(register_page))
        .route("/account/invites", post(create_registration_invite))
        .route("/login", get(login_page))
        .route("/auth/register/start", post(register_start))
        .route("/auth/register/finish", post(register_finish))
        .route("/auth/login/start", post(login_start))
        .route("/auth/login/finish", post(login_finish))
        .route("/auth/passkeys/start", post(add_passkey_start))
        .route("/auth/passkeys/finish", post(add_passkey_finish))
        .route("/logout", post(logout))
        .route("/account", get(account_page))
        .route("/account/display-name", post(update_display_name))
        .route("/account/passkeys", get(passkeys_page))
        .route("/account/passkeys/{id}/remove", post(remove_passkey))
        .route("/account/passkeys/{id}/rename", post(rename_passkey))
        .route("/auth/recovery-codes/start", post(recovery_codes_start))
        .route("/auth/recovery-codes/finish", post(recovery_codes_finish))
        .route("/account/recovery", get(recovery_page))
        .route("/account/recovery", post(recover_account))
        .route("/account/delete", post(delete_account))
        .route("/account/wishlists", get(account_wishlists))
        .route("/account/wishlists/{id}", get(wishlist_detail))
        .route("/wishlists", post(create_wishlist))
        .route("/wishlists/{id}", post(update_wishlist))
        .route("/wishlists/{id}/delete", post(delete_wishlist))
        .route(
            "/wishlists/{id}/items",
            post(create_item).layer(DefaultBodyLimit::max(6 * 1024 * 1024)),
        )
        .route("/wishlists/{id}/items/{item_id}/delete", post(delete_item))
        .route(
            "/wishlists/{id}/items/{item_id}/reopen",
            post(reopen_item_availability),
        )
        .route(
            "/wishlists/{id}/items/{item_id}",
            post(update_item).layer(DefaultBodyLimit::max(6 * 1024 * 1024)),
        )
        .route("/w/{public_id}/items/{item_id}/photo", get(item_image))
        .route("/wishlists/{id}/items/{item_id}/order", post(reorder_item))
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .route("/w/{public_id}", get(public_wishlist))
        .route("/w/{public_id}/claim", post(create_claim))
        .route(
            "/w/{public_id}/claims/{claim_id}/release",
            post(release_vault_claim),
        )
        .route("/w/{public_id}/password", post(verify_wishlist_password))
        .route("/claims/manage/{token}", get(manage_claim))
        .route("/claims/manage/{token}/release", post(release_claim))
        .route("/robots.txt", get(robots))
        .nest_service("/static", ServeDir::new("static"))
        .with_state(AppState {
            pool,
            webauthn,
            image_storage_path,
            rate_limiter: Arc::new(RateLimiter::default()),
        })
}

fn source_key(connect: ClientAddress) -> String {
    connect
        .0
        .map(|addr| addr.ip().to_string())
        .unwrap_or_else(|| "unknown-client".to_owned())
}

fn within_rate_limit(
    limiter: &RateLimiter,
    key: &str,
    source: &str,
    limit: usize,
    window: Duration,
) -> bool {
    limiter.allow(format!("key:{key}"), limit, window)
        && limiter.allow(format!("source:{source}"), limit.saturating_mul(5), window)
}

#[derive(Deserialize)]
struct RegisterStart {
    display_name: String,
    #[serde(default)]
    invite_token: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", content = "state")]
enum CeremonyState {
    Registration(PasskeyRegistration),
    Authentication(DiscoverableAuthentication),
    PasskeyAuthentication(PasskeyAuthentication),
}

#[derive(Template)]
#[template(path = "register.html")]
struct AuthPage {
    error: String,
    invite_token: String,
    can_register: bool,
}

#[derive(Template)]
#[template(path = "passkeys.html")]
struct PasskeysPage {
    passkeys: Vec<PasskeySummary>,
    only_one: bool,
    csrf: String,
}

#[derive(Template)]
#[template(path = "account.html")]
struct AccountPage {
    display_name: String,
    account_name: String,
    csrf: String,
    invite_url: String,
}

struct PasskeySummary {
    id: Uuid,
    name: String,
    created: String,
    last_used: String,
}

#[derive(Template)]
#[template(path = "recovery.html")]
struct RecoveryPage;

#[derive(Template)]
#[template(path = "wishlists.html")]
struct WishlistsPage {
    display_name: String,
    lists: Vec<WishlistSummary>,
    csrf: String,
    total_items: i64,
}

#[derive(askama::Template)]
#[template(path = "login.html")]
struct LoginPage;

#[derive(serde::Serialize)]
struct WishlistSummary {
    id: Uuid,
    title: String,
    description: String,
    public_url: String,
    item_count: i64,
    visibility: String,
    edited: String,
}

#[derive(Template)]
#[template(path = "wishlist_detail.html")]
struct WishlistDetailPage {
    list: WishlistDetail,
    display_name: String,
    csrf: String,
    availability_reopened: bool,
}

struct WishlistDetail {
    id: Uuid,
    title: String,
    description: String,
    likes: String,
    dislikes: String,
    visibility: String,
    public_url: String,
    items: Vec<ItemSummary>,
    total_items: usize,
    page_start: usize,
    has_next_page: bool,
    next_page_start: usize,
    has_previous_page: bool,
    previous_page_start: usize,
}

#[derive(Deserialize, Default)]
struct WishlistItemsPage {
    #[serde(default)]
    start: usize,
    #[serde(default)]
    availability_reopened: Option<String>,
}

#[derive(serde::Serialize)]
struct ItemSummary {
    id: Uuid,
    name: String,
    description: String,
    price_minor: Option<i64>,
    currency: String,
    product_url: Option<String>,
    quantity: i32,
    unlimited: bool,
    renewal_months: Option<i32>,
    available: bool,
    sort_order: i32,
    price_input: String,
    price_display: Option<String>,
    image_url: Option<String>,
}

async fn register_page(
    State(state): State<AppState>,
    Query(query): Query<RegisterPageQuery>,
) -> Response {
    let bootstrap: bool = sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM users)")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(false);
    let valid_invite =
        !query.invite.is_empty() && invite_is_valid(&state.pool, &query.invite).await;
    if !bootstrap && !valid_invite {
        return render(AuthPage {
            error: "Registration is invite-only. Ask a family member for a current invite link."
                .to_owned(),
            invite_token: String::new(),
            can_register: false,
        });
    }
    render(AuthPage {
        error: String::new(),
        invite_token: query.invite,
        can_register: true,
    })
}

#[derive(Deserialize, Default)]
struct RegisterPageQuery {
    #[serde(default)]
    invite: String,
}

async fn invite_is_valid(pool: &PgPool, token: &str) -> bool {
    let Ok(secret) = URL_SAFE_NO_PAD.decode(token.as_bytes()) else {
        return false;
    };
    if secret.len() != 32 {
        return false;
    }
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM registration_invites WHERE token_hash=$1 AND used_at IS NULL AND expires_at > now())")
        .bind(Sha256::digest(secret).to_vec()).fetch_one(pool).await.unwrap_or(false)
}

async fn create_registration_invite(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    if sqlx::query("INSERT INTO registration_invites (token_hash, created_by, expires_at) VALUES ($1, $2, now() + interval '7 days')")
        .bind(Sha256::digest(secret).to_vec()).bind(user_id).execute(&state.pool).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Redirect::to(&format!(
        "/account?invite={}",
        URL_SAFE_NO_PAD.encode(secret)
    ))
    .into_response()
}
async fn login_page() -> Response {
    render(LoginPage)
}

async fn register_start(
    State(state): State<AppState>,
    connect: ClientAddress,
    Json(input): Json<RegisterStart>,
) -> Response {
    let source = source_key(connect);
    if !within_rate_limit(
        &state.rate_limiter,
        "registration",
        &source,
        3,
        Duration::from_secs(3600),
    ) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Please wait before trying again.",
        )
            .into_response();
    }
    if input.display_name.trim().is_empty() || input.display_name.chars().count() > 80 {
        return (StatusCode::BAD_REQUEST, "Invalid display name.").into_response();
    }
    let bootstrap: bool = sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM users)")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(false);
    if !bootstrap {
        let Ok(secret) = URL_SAFE_NO_PAD.decode(input.invite_token.as_bytes()) else {
            return (StatusCode::FORBIDDEN, "A valid invite link is required.").into_response();
        };
        if secret.len() != 32 {
            return (StatusCode::FORBIDDEN, "A valid invite link is required.").into_response();
        }
        let consumed = sqlx::query("UPDATE registration_invites SET used_at=now() WHERE token_hash=$1 AND used_at IS NULL AND expires_at > now()")
            .bind(Sha256::digest(secret).to_vec()).execute(&state.pool).await;
        if !matches!(consumed, Ok(result) if result.rows_affected() == 1) {
            return (
                StatusCode::FORBIDDEN,
                "This invite link is invalid, expired, or already used.",
            )
                .into_response();
        }
    }
    let user_id = Uuid::new_v4();
    // Keep the generated legacy/recovery identifier within the schema's
    // 32-character account_name limit.
    let account_name = format!("account-{}", &user_id.simple().to_string()[..24]);
    let mut user_handle = [0u8; 32];
    OsRng.fill_bytes(&mut user_handle);
    let inserted = sqlx::query(
        "INSERT INTO users (id, webauthn_user_handle, account_name, display_name) VALUES ($1, $2, $3, $4)",
    ).bind(user_id).bind(user_handle.as_slice()).bind(&account_name).bind(input.display_name.trim())
        .execute(&state.pool).await;
    if let Err(error) = inserted {
        tracing::error!(?error, "could not insert generated account identifier");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let (options, registration) = match state.webauthn.start_passkey_registration(
        user_id,
        &account_name,
        input.display_name.trim(),
        None,
    ) {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(?error, "could not start WebAuthn registration");
            let _ = sqlx::query("DELETE FROM users WHERE id = $1")
                .bind(user_id)
                .execute(&state.pool)
                .await;
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let options = match resident_registration_options(options) {
        Ok(options) => options,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let challenge_id = match save_ceremony(
        &state.pool,
        Some(user_id),
        "registration",
        CeremonyState::Registration(registration),
        &options,
    )
    .await
    {
        Ok(id) => id,
        Err(_) => {
            let _ = sqlx::query("DELETE FROM users WHERE id = $1")
                .bind(user_id)
                .execute(&state.pool)
                .await;
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let mut response = Json(options).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "wishlist_pending={user_id}.{challenge_id}; Path=/; HttpOnly; SameSite=Strict; Secure; Max-Age=600"
        ))
        .unwrap(),
    );
    response
}

async fn register_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(credential): Json<Value>,
) -> Response {
    let Some((user_id, challenge_id)) = pending_ceremony(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(state_data) = load_ceremony(&state.pool, user_id, "registration", challenge_id).await
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(CeremonyState::Registration(registration)) =
        serde_json::from_slice::<CeremonyState>(&state_data)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let name = credential
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Passkey")
        .trim()
        .to_owned();
    let Ok(credential) = serde_json::from_value::<RegisterPublicKeyCredential>(credential.clone())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let passkey = match state
        .webauthn
        .finish_passkey_registration(&credential, &registration)
    {
        Ok(passkey) => passkey,
        Err(error) => {
            tracing::warn!(?error, "WebAuthn registration verification failed");
            return (StatusCode::UNAUTHORIZED, "Passkey registration failed.").into_response();
        }
    };
    let credential_id = match credential_id(&credential) {
        Some(id) => id,
        None => return StatusCode::BAD_REQUEST.into_response(),
    };
    let serialized = match serde_json::to_vec(&passkey) {
        Ok(value) => value,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let name = if name.is_empty() {
        "Passkey"
    } else {
        name.as_str()
    };
    if name.chars().count() > 80 {
        let _ = tx.rollback().await;
        return StatusCode::BAD_REQUEST.into_response();
    }
    let result = sqlx::query(
        "INSERT INTO passkeys (user_id, credential_id, public_key, name) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(credential_id)
    .bind(serialized)
    .bind(name)
    .execute(&mut *tx)
    .await;
    if result.is_err() {
        let _ = tx.rollback().await;
        return (StatusCode::CONFLICT, "This passkey is already registered.").into_response();
    }
    let _ = sqlx::query(
        "UPDATE webauthn_challenges SET consumed_at = now() WHERE id = $1 AND consumed_at IS NULL",
    )
    .bind(challenge_id)
    .execute(&mut *tx)
    .await;
    let (session_token, session_hash, csrf) = new_secret_triplet();
    if sqlx::query("INSERT INTO sessions (user_id, token_hash, csrf_secret, expires_at) VALUES ($1, $2, $3, now() + interval '30 days')")
        .bind(user_id).bind(session_hash).bind(csrf.as_slice()).execute(&mut *tx).await.is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let codes = match insert_recovery_codes(&mut tx, user_id).await {
        Ok(codes) => codes,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let account_name: String =
        match sqlx::query_scalar("SELECT account_name FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await
        {
            Ok(account_name) => account_name,
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    if tx.commit().await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Json(
        serde_json::json!({"ok": true, "account_name": account_name, "recovery_codes": codes}),
    )
    .into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "__Host-wishlist_session={session_token}; Path=/; HttpOnly; SameSite=Lax; Secure"
        ))
        .unwrap(),
    );
    response
}

async fn login_start(State(state): State<AppState>, connect: ClientAddress) -> Response {
    let source = source_key(connect);
    if !within_rate_limit(
        &state.rate_limiter,
        &format!("discoverable-login:{source}"),
        &source,
        10,
        Duration::from_secs(900),
    ) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Please wait before trying again.",
        )
            .into_response();
    }
    let (options, authentication) = match state.webauthn.start_discoverable_authentication() {
        Ok(value) => value,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut options = match serde_json::to_value(options) {
        Ok(value) => value,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    // webauthn-rs creates conditional-mediation options here. We present a
    // direct passkey prompt instead of requiring a username/autofill field.
    if let Some(object) = options.as_object_mut() {
        object.remove("mediation");
    }
    let challenge_id = match save_ceremony(
        &state.pool,
        None,
        "authentication",
        CeremonyState::Authentication(authentication),
        &options,
    )
    .await
    {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut response = Json(options).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "wishlist_pending=discoverable.{challenge_id}; Path=/; HttpOnly; SameSite=Strict; Secure; Max-Age=600"
        ))
        .unwrap(),
    );
    response
}

async fn login_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    connect: ClientAddress,
    Json(credential): Json<Value>,
) -> Response {
    let Some(challenge_id) = pending_discoverable_challenge(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let source = source_key(connect);
    if !within_rate_limit(
        &state.rate_limiter,
        &challenge_id.to_string(),
        &source,
        10,
        Duration::from_secs(900),
    ) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Please wait before trying again.",
        )
            .into_response();
    }
    let Some(state_data) = load_discoverable_ceremony(&state.pool, challenge_id).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(CeremonyState::Authentication(authentication)) =
        serde_json::from_slice::<CeremonyState>(&state_data)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(credential) = serde_json::from_value::<PublicKeyCredential>(credential.clone()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let (user_id, credential_id) = match state
        .webauthn
        .identify_discoverable_authentication(&credential)
    {
        Ok(identity) => identity,
        Err(error) => {
            tracing::warn!(?error, "could not identify discoverable passkey");
            return (StatusCode::UNAUTHORIZED, "Invalid passkey.").into_response();
        }
    };
    let stored: Option<(Uuid, Vec<u8>)> = sqlx::query_as(
        "SELECT id, public_key FROM passkeys WHERE user_id = $1 AND credential_id = $2",
    )
    .bind(user_id)
    .bind(credential_id)
    .fetch_optional(&state.pool)
    .await
    .unwrap_or(None);
    let Some((passkey_id, public_key)) = stored else {
        return (StatusCode::UNAUTHORIZED, "Invalid passkey.").into_response();
    };
    let Ok(mut passkey) = serde_json::from_slice::<Passkey>(&public_key) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let discoverable_key = DiscoverableKey::from(&passkey);
    let result = match state.webauthn.finish_discoverable_authentication(
        &credential,
        authentication,
        &[discoverable_key],
    ) {
        Ok(result) => result,
        Err(error) => {
            tracing::warn!(?error, "WebAuthn authentication failed");
            return (StatusCode::UNAUTHORIZED, "Invalid account or passkey.").into_response();
        }
    };
    passkey.update_credential(&result);
    let _ = sqlx::query("UPDATE passkeys SET public_key = $1, last_used_at = now() WHERE id = $2")
        .bind(serde_json::to_vec(&passkey).unwrap_or_default())
        .bind(passkey_id)
        .execute(&state.pool)
        .await;
    let _ = sqlx::query("UPDATE webauthn_challenges SET consumed_at = now() WHERE id = $1")
        .bind(challenge_id)
        .execute(&state.pool)
        .await;
    let (session_token, session_hash, csrf) = new_secret_triplet();
    if sqlx::query("INSERT INTO sessions (user_id, token_hash, csrf_secret, expires_at) VALUES ($1, $2, $3, now() + interval '30 days')")
        .bind(user_id).bind(session_hash).bind(csrf.as_slice()).execute(&state.pool).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Json(serde_json::json!({"ok": true})).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "__Host-wishlist_session={session_token}; Path=/; HttpOnly; SameSite=Lax; Secure"
        ))
        .unwrap(),
    );
    response
}

async fn save_ceremony<T: Serialize>(
    pool: &PgPool,
    user_id: Option<Uuid>,
    purpose: &str,
    state: CeremonyState,
    options: &T,
) -> Result<Uuid, sqlx::Error> {
    let state_data =
        serde_json::to_vec(&state).map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    let options_value =
        serde_json::to_value(options).map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    let challenge_text = options_value
        .pointer("/publicKey/challenge")
        .and_then(Value::as_str)
        .or_else(|| options_value.pointer("/challenge").and_then(Value::as_str))
        .ok_or_else(|| sqlx::Error::Protocol("WebAuthn response lacked challenge".to_owned()))?;
    let challenge = URL_SAFE_NO_PAD
        .decode(challenge_text)
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    sqlx::query_scalar("INSERT INTO webauthn_challenges (user_id, purpose, challenge, state_data, expires_at) VALUES ($1, $2::webauthn_challenge_purpose, $3, $4, now() + interval '5 minutes') RETURNING id")
        .bind(user_id).bind(purpose).bind(challenge).bind(state_data).fetch_one(pool).await
}

async fn load_ceremony(
    pool: &PgPool,
    user_id: Uuid,
    purpose: &str,
    challenge_id: Uuid,
) -> Option<Vec<u8>> {
    // Consume atomically before checking the assertion: concurrent/replayed
    // submissions must not be able to create multiple authenticated sessions.
    sqlx::query_scalar::<_, Vec<u8>>(
        r#"UPDATE webauthn_challenges
        SET consumed_at = now()
        WHERE id = $3 AND user_id = $1 AND purpose = $2::webauthn_challenge_purpose
          AND consumed_at IS NULL AND expires_at > now()
        RETURNING state_data"#,
    )
    .bind(user_id)
    .bind(purpose)
    .bind(challenge_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

async fn load_discoverable_ceremony(pool: &PgPool, challenge_id: Uuid) -> Option<Vec<u8>> {
    // The account is intentionally unknown until the authenticator returns its
    // discoverable credential's user handle.
    sqlx::query_scalar::<_, Vec<u8>>(
        r#"UPDATE webauthn_challenges
        SET consumed_at = now()
        WHERE id = $1 AND user_id IS NULL
          AND purpose = 'authentication'::webauthn_challenge_purpose
          AND consumed_at IS NULL AND expires_at > now()
        RETURNING state_data"#,
    )
    .bind(challenge_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

fn pending_ceremony(headers: &HeaderMap) -> Option<(Uuid, Uuid)> {
    let pending = cookie_value(headers, "wishlist_pending")?;
    let (user_id, challenge_id) = pending.split_once('.')?;
    Some((
        Uuid::parse_str(user_id).ok()?,
        Uuid::parse_str(challenge_id).ok()?,
    ))
}

fn pending_discoverable_challenge(headers: &HeaderMap) -> Option<Uuid> {
    let pending = cookie_value(headers, "wishlist_pending")?;
    let challenge_id = pending.strip_prefix("discoverable.")?;
    Uuid::parse_str(challenge_id).ok()
}

fn resident_registration_options<T: Serialize>(options: T) -> Result<Value, String> {
    let mut options = serde_json::to_value(options).map_err(|error| error.to_string())?;
    let selection = options
        .pointer_mut("/publicKey/authenticatorSelection")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "missing authenticator selection".to_owned())?;
    selection.insert(
        "residentKey".to_owned(),
        Value::String("required".to_owned()),
    );
    selection.insert("requireResidentKey".to_owned(), Value::Bool(true));
    Ok(options)
}

fn credential_id(credential: &RegisterPublicKeyCredential) -> Option<Vec<u8>> {
    let value = serde_json::to_value(credential).ok()?;
    let id = value.get("id")?.as_str()?;
    URL_SAFE_NO_PAD.decode(id.as_bytes()).ok()
}

fn new_secret_triplet() -> (String, Vec<u8>, [u8; 32]) {
    let mut token = [0u8; 32];
    let mut csrf = [0u8; 32];
    OsRng.fill_bytes(&mut token);
    OsRng.fill_bytes(&mut csrf);
    let encoded = URL_SAFE_NO_PAD.encode(token);
    let hash = Sha256::digest(encoded.as_bytes()).to_vec();
    (encoded, hash, csrf)
}

async fn insert_recovery_codes(
    connection: &mut sqlx::PgConnection,
    user_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    let mut codes = Vec::new();
    for _ in 0..10 {
        let mut bytes = [0u8; 16];
        OsRng.fill_bytes(&mut bytes);
        let code = URL_SAFE_NO_PAD.encode(bytes);
        let hash = Sha256::digest(code.as_bytes()).to_vec();
        sqlx::query("INSERT INTO recovery_codes (user_id, code_hash) VALUES ($1, $2)")
            .bind(user_id)
            .bind(hash)
            .execute(&mut *connection)
            .await?;
        codes.push(code);
    }
    Ok(codes)
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some((_, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/").into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(token) = cookie_value(&headers, "__Host-wishlist_session") {
        let hash = Sha256::digest(token.as_bytes()).to_vec();
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(hash)
            .execute(&state.pool)
            .await;
    }
    let mut response = Redirect::to("/").into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_static(
            "__Host-wishlist_session=; Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=0",
        ),
    );
    response
}

fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(axum::http::header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|piece| piece.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

async fn authenticated_user(pool: &PgPool, headers: &HeaderMap) -> Option<(Uuid, [u8; 32])> {
    let token = cookie_value(headers, "__Host-wishlist_session")?;
    let hash = Sha256::digest(token.as_bytes()).to_vec();
    let row = sqlx::query_as::<_, (Uuid, Vec<u8>)>(
        "SELECT user_id, csrf_secret FROM sessions WHERE token_hash = $1 AND expires_at > now()",
    )
    .bind(hash)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()?;
    let csrf: [u8; 32] = row.1.try_into().ok()?;
    Some((row.0, csrf))
}

fn check_csrf_value(value: &str, expected: &[u8; 32]) -> bool {
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(value) else {
        return false;
    };
    bytes.len() == expected.len()
        && bytes
            .iter()
            .zip(expected)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

async fn account_page(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<InviteDisplayQuery>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    let user = sqlx::query_as::<_, (String, String)>(
        "SELECT display_name, account_name FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_one(&state.pool)
    .await;
    match user {
        Ok((display_name, account_name)) => render(AccountPage {
            display_name,
            account_name,
            csrf: URL_SAFE_NO_PAD.encode(csrf),
            invite_url: if invite_is_valid(&state.pool, &query.invite).await {
                absolute_invite_url(&headers, &query.invite)
            } else {
                String::new()
            },
        }),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn absolute_invite_url(headers: &HeaderMap, token: &str) -> String {
    let host = headers
        .get("host")
        .and_then(|value| value.to_str().ok())
        .filter(|host| !host.is_empty());
    let Some(host) = host else {
        return format!("/register?invite={token}");
    };
    let forwarded_proto = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|scheme| matches!(*scheme, "http" | "https"));
    let scheme = forwarded_proto.unwrap_or(
        if host.starts_with("localhost") || host.starts_with("127.0.0.1") {
            "http"
        } else {
            "https"
        },
    );
    format!("{scheme}://{host}/register?invite={token}")
}

#[derive(Deserialize)]
struct DisplayNameForm {
    display_name: String,
    csrf: String,
}

async fn update_display_name(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<DisplayNameForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let display_name = form.display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 80 {
        return (
            StatusCode::BAD_REQUEST,
            "Display name must be between 1 and 80 characters.",
        )
            .into_response();
    }
    match sqlx::query("UPDATE users SET display_name = $1 WHERE id = $2")
        .bind(display_name)
        .bind(user_id)
        .execute(&state.pool)
        .await
    {
        Ok(result) if result.rows_affected() == 1 => Redirect::to("/account").into_response(),
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize, Default)]
struct InviteDisplayQuery {
    #[serde(default)]
    invite: String,
}

async fn wishlist_overview(state: AppState, headers: HeaderMap) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    let display_name =
        sqlx::query_scalar::<_, String>("SELECT display_name FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&state.pool)
            .await;
    let Ok(display_name) = display_name else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let total_items = match sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM wishlist_items i JOIN wishlists w ON w.id = i.wishlist_id WHERE w.owner_id = $1 AND w.deleted_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(&state.pool)
    .await
    {
        Ok(count) => count,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let rows = sqlx::query_as::<_, (Uuid, String, String, Vec<u8>, i64, String, String)>(
        "SELECT w.id, w.title, w.description, w.public_id, count(i.id), w.access_mode::text, to_char(w.updated_at, 'FMDD Mon YYYY') FROM wishlists w LEFT JOIN wishlist_items i ON i.wishlist_id = w.id WHERE w.owner_id = $1 AND w.deleted_at IS NULL GROUP BY w.id ORDER BY w.updated_at DESC",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await;
    let Ok(rows) = rows else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let lists = rows
        .into_iter()
        .map(
            |(id, title, description, public_id, item_count, visibility, edited)| WishlistSummary {
                id,
                title,
                description,
                public_url: absolute_public_url(&headers, &public_id),
                item_count,
                visibility,
                edited,
            },
        )
        .collect();
    render(WishlistsPage {
        display_name,
        lists,
        csrf: URL_SAFE_NO_PAD.encode(csrf),
        total_items,
    })
}

async fn passkeys_page(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    let rows = sqlx::query_as::<_, (Uuid, String, String, String)>(
        "SELECT id, name, to_char(created_at, 'FMDD Mon YYYY'), COALESCE(to_char(last_used_at, 'FMDD Mon YYYY'), 'Not used yet') FROM passkeys WHERE user_id = $1 ORDER BY created_at",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await;
    match rows {
        Ok(passkeys) => render(PasskeysPage {
            passkeys: passkeys
                .into_iter()
                .map(|(id, name, created, last_used)| PasskeySummary {
                    id,
                    name,
                    created,
                    last_used,
                })
                .collect(),
            only_one: sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM passkeys WHERE user_id = $1",
            )
            .bind(user_id)
            .fetch_one(&state.pool)
            .await
            .unwrap_or(0)
                == 1,
            csrf: URL_SAFE_NO_PAD.encode(csrf),
        }),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn add_passkey_start(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(csrf_value) = headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
    else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if !check_csrf_value(csrf_value, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let user = sqlx::query_as::<_, (String, String)>(
        "SELECT account_name, display_name FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await;
    let Ok(Some((account_name, display_name))) = user else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let (options, registration) =
        match state
            .webauthn
            .start_passkey_registration(user_id, &account_name, &display_name, None)
        {
            Ok(value) => value,
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    let options = match resident_registration_options(options) {
        Ok(options) => options,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let challenge_id = match save_ceremony(
        &state.pool,
        Some(user_id),
        "registration",
        CeremonyState::Registration(registration),
        &options,
    )
    .await
    {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut response = Json(options).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "wishlist_pending={user_id}.{challenge_id}; Path=/; HttpOnly; SameSite=Strict; Secure; Max-Age=600"
        ))
        .unwrap(),
    );
    response
}

async fn add_passkey_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(value): Json<Value>,
) -> Response {
    let Some((user_id, challenge_id)) = pending_ceremony(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    // Require the already-authenticated account session as well as the short-
    // lived pending ceremony cookie.
    let Some((session_user, _)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if session_user != user_id {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(state_data) = load_ceremony(&state.pool, user_id, "registration", challenge_id).await
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(CeremonyState::Registration(registration)) =
        serde_json::from_slice::<CeremonyState>(&state_data)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(credential) = serde_json::from_value::<RegisterPublicKeyCredential>(value.clone())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let passkey = match state
        .webauthn
        .finish_passkey_registration(&credential, &registration)
    {
        Ok(passkey) => passkey,
        Err(_) => {
            return (StatusCode::UNAUTHORIZED, "Passkey registration failed.").into_response();
        }
    };
    let Some(credential_id) = credential_id(&credential) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let encoded = match serde_json::to_vec(&passkey) {
        Ok(value) => value,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Passkey")
        .trim();
    let name = if name.is_empty() { "Passkey" } else { name };
    if name.chars().count() > 80 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    if sqlx::query(
        "INSERT INTO passkeys (user_id, credential_id, public_key, name) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(credential_id)
    .bind(encoded)
    .bind(name)
    .execute(&mut *tx)
    .await
    .is_err()
    {
        let _ = tx.rollback().await;
        return (StatusCode::CONFLICT, "This passkey is already registered.").into_response();
    }
    let _ = sqlx::query("UPDATE webauthn_challenges SET consumed_at = now() WHERE id = $1")
        .bind(challenge_id)
        .execute(&mut *tx)
        .await;
    if tx.commit().await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(serde_json::json!({"ok": true})).into_response()
}

async fn recovery_codes_start(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some(value) = headers.get("x-csrf-token").and_then(|v| v.to_str().ok()) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if !check_csrf_value(value, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let rows = match sqlx::query_as::<_, (Vec<u8>, Vec<u8>)>(
        "SELECT credential_id, public_key FROM passkeys WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await
    {
        Ok(rows) if !rows.is_empty() => rows,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "Add a passkey before regenerating recovery codes.",
            )
                .into_response();
        }
    };
    let mut passkeys = Vec::with_capacity(rows.len());
    for (_, bytes) in &rows {
        let Ok(passkey) = serde_json::from_slice::<Passkey>(bytes) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        passkeys.push(passkey);
    }
    let (options, authentication) = match state.webauthn.start_passkey_authentication(&passkeys) {
        Ok(value) => value,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let challenge_id = match save_ceremony(
        &state.pool,
        Some(user_id),
        "authentication",
        CeremonyState::PasskeyAuthentication(authentication),
        &options,
    )
    .await
    {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut response = Json(options).into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "wishlist_pending={user_id}.{challenge_id}; Path=/; HttpOnly; SameSite=Strict; Secure; Max-Age=600"
        )).unwrap(),
    );
    response
}

async fn recovery_codes_finish(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(value): Json<Value>,
) -> Response {
    let Some((user_id, challenge_id)) = pending_ceremony(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Some((session_user, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if session_user != user_id {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(value_csrf) = headers.get("x-csrf-token").and_then(|v| v.to_str().ok()) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if !check_csrf_value(value_csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(state_data) =
        load_ceremony(&state.pool, user_id, "authentication", challenge_id).await
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(CeremonyState::PasskeyAuthentication(authentication)) =
        serde_json::from_slice::<CeremonyState>(&state_data)
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(credential) = serde_json::from_value::<PublicKeyCredential>(value) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let result = match state
        .webauthn
        .finish_passkey_authentication(&credential, &authentication)
    {
        Ok(result) => result,
        Err(_) => {
            return (StatusCode::UNAUTHORIZED, "Passkey verification failed.").into_response();
        }
    };
    let Some(id) = serde_json::to_value(&credential)
        .ok()
        .and_then(|value| value.get("id").and_then(Value::as_str).map(str::to_owned))
        .and_then(|id| URL_SAFE_NO_PAD.decode(id.as_bytes()).ok())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let stored: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT public_key FROM passkeys WHERE user_id = $1 AND credential_id = $2",
    )
    .bind(user_id)
    .bind(&id)
    .fetch_optional(&state.pool)
    .await
    .ok()
    .flatten();
    let Some(stored) = stored else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(mut passkey) = serde_json::from_slice::<Passkey>(&stored) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    passkey.update_credential(&result);
    let Ok(encoded_passkey) = serde_json::to_vec(&passkey) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let account_name =
        sqlx::query_scalar::<_, String>("SELECT account_name FROM users WHERE id = $1 FOR UPDATE")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
            .ok()
            .flatten();
    let Some(account_name) = account_name else {
        let _ = tx.rollback().await;
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if sqlx::query("DELETE FROM recovery_codes WHERE user_id = $1").bind(user_id)
        .execute(&mut *tx).await.is_err()
        || sqlx::query("UPDATE passkeys SET public_key = $3, last_used_at = now() WHERE user_id = $1 AND credential_id = $2")
            .bind(user_id).bind(&id).bind(encoded_passkey).execute(&mut *tx).await.is_err() {
        let _ = tx.rollback().await;
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let codes = match insert_recovery_codes(&mut tx, user_id).await {
        Ok(codes) => codes,
        Err(_) => {
            let _ = tx.rollback().await;
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    if tx.commit().await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(serde_json::json!({"account_name": account_name, "recovery_codes": codes})).into_response()
}

async fn remove_passkey(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    if sqlx::query("SELECT id FROM users WHERE id = $1 FOR UPDATE")
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await
        .ok()
        .flatten()
        .is_none()
    {
        let _ = tx.rollback().await;
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let count = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM passkeys WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await;
    if !matches!(count, Ok(n) if n > 1) {
        let _ = tx.rollback().await;
        return (
            StatusCode::CONFLICT,
            "An account must keep at least one passkey.",
        )
            .into_response();
    }
    let deleted = sqlx::query("DELETE FROM passkeys WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(&mut *tx)
        .await;
    let Ok(deleted) = deleted else {
        let _ = tx.rollback().await;
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let _ = tx.commit().await;
    if deleted.rows_affected() == 1 {
        Redirect::to("/account/passkeys").into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

#[derive(Deserialize)]
struct RenamePasskeyForm {
    name: String,
    csrf: String,
}

async fn rename_passkey(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Form(form): Form<RenamePasskeyForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let name = form.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return (
            StatusCode::BAD_REQUEST,
            "Name must be between 1 and 80 characters.",
        )
            .into_response();
    }
    match sqlx::query("UPDATE passkeys SET name = $1 WHERE id = $2 AND user_id = $3")
        .bind(name)
        .bind(id)
        .bind(user_id)
        .execute(&state.pool)
        .await
    {
        Ok(result) if result.rows_affected() == 1 => {
            Redirect::to("/account/passkeys").into_response()
        }
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn recovery_page() -> Response {
    render(RecoveryPage)
}

#[derive(Deserialize)]
struct RecoveryForm {
    account_name: String,
    code: String,
}
async fn recover_account(
    State(state): State<AppState>,
    connect: ClientAddress,
    Form(form): Form<RecoveryForm>,
) -> Response {
    let account_name = form.account_name.trim().to_ascii_lowercase();
    let source = source_key(connect);
    if !within_rate_limit(
        &state.rate_limiter,
        &account_name,
        &source,
        5,
        Duration::from_secs(3600),
    ) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Please wait before trying again.",
        )
            .into_response();
    }
    let code_hash = Sha256::digest(form.code.trim().as_bytes()).to_vec();
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let consumed = sqlx::query_scalar::<_, Uuid>(
        r#"UPDATE recovery_codes SET used_at = now()
        WHERE id = (SELECT rc.id FROM recovery_codes rc JOIN users u ON u.id = rc.user_id
          WHERE u.account_name = $1 AND rc.code_hash = $2 AND rc.used_at IS NULL
          LIMIT 1 FOR UPDATE OF rc SKIP LOCKED)
        RETURNING user_id"#,
    )
    .bind(account_name)
    .bind(code_hash)
    .fetch_optional(&mut *tx)
    .await;
    let Ok(Some(user_id)) = consumed else {
        let _ = tx.rollback().await;
        return (
            StatusCode::UNAUTHORIZED,
            "Account name or recovery code was invalid.",
        )
            .into_response();
    };
    let _ = sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await;
    let (token, hash, csrf) = new_secret_triplet();
    if sqlx::query("INSERT INTO sessions (user_id, token_hash, csrf_secret, expires_at) VALUES ($1, $2, $3, now() + interval '30 days')")
        .bind(user_id).bind(hash).bind(csrf.as_slice()).execute(&mut *tx).await.is_err() || tx.commit().await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Redirect::to("/account/passkeys").into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "__Host-wishlist_session={token}; Path=/; HttpOnly; SameSite=Lax; Secure"
        ))
        .unwrap(),
    );
    response
}

async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<DeleteAccountForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if form.confirmation != "yes" {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&state.pool)
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Redirect::to("/").into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_static(
            "__Host-wishlist_session=; Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=0",
        ),
    );
    response
}

#[derive(Deserialize)]
struct DeleteAccountForm {
    csrf: String,
    confirmation: String,
}

async fn account_wishlists(State(state): State<AppState>, headers: HeaderMap) -> Response {
    wishlist_overview(state, headers).await
}

async fn wishlist_detail(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(page): Query<WishlistItemsPage>,
    headers: HeaderMap,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return Redirect::to("/login").into_response();
    };
    let row = sqlx::query_as::<_, (Uuid, String, String, String, String, String, Vec<u8>)>(
        "SELECT id, title, description, likes, dislikes, access_mode::text, public_id FROM wishlists WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await;
    let Ok(Some((id, title, description, likes, dislikes, visibility, public_id))) = row else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let display_name =
        sqlx::query_scalar::<_, String>("SELECT display_name FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&state.pool)
            .await;
    let Ok(display_name) = display_name else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let item_rows = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            String,
            Option<i64>,
            String,
            Option<String>,
            i32,
            bool,
            i32,
            Option<i32>,
            bool,
            Option<String>,
        ),
    >(
        r#"SELECT i.id, i.name, i.description, i.price_minor, i.currency, i.product_url,
                  i.max_quantity, i.is_unlimited, i.sort_order, i.renewal_months,
                  (i.is_unlimited OR COALESCE((
                    SELECT SUM(c.quantity) FROM claims c WHERE c.item_id = i.id
                      AND (i.renewal_months IS NULL OR c.created_at >=
                           now() - make_interval(months => i.renewal_months))
                   ), 0) < i.max_quantity), i.image_key
           FROM wishlist_items i WHERE i.wishlist_id = $1 ORDER BY i.sort_order, i.id"#,
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await;
    let Ok(item_rows) = item_rows else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let total_items = item_rows.len();
    const ITEMS_PER_PAGE: usize = 6;
    let max_start = total_items.saturating_sub(1) / ITEMS_PER_PAGE * ITEMS_PER_PAGE;
    let page_start = (page.start / ITEMS_PER_PAGE * ITEMS_PER_PAGE).min(max_start);
    let items = item_rows
        .into_iter()
        .skip(page_start)
        .take(ITEMS_PER_PAGE)
        .map(
            |(
                id,
                name,
                description,
                price_minor,
                currency,
                product_url,
                quantity,
                unlimited,
                sort_order,
                renewal_months,
                available,
                image_key,
            )| ItemSummary {
                id,
                name,
                description,
                price_minor,
                currency: currency.clone(),
                product_url,
                quantity,
                unlimited,
                renewal_months,
                available,
                sort_order,
                price_input: price_minor
                    .map(|amount| minor_to_input(amount, &currency))
                    .unwrap_or_default(),
                price_display: price_minor.map(|amount| format_price(amount, &currency)),
                image_url: image_key
                    .map(|_| format!("/w/{}/items/{id}/photo", URL_SAFE_NO_PAD.encode(&public_id))),
            },
        )
        .collect();
    render(WishlistDetailPage {
        list: WishlistDetail {
            id,
            title,
            description,
            likes,
            dislikes,
            visibility,
            public_url: absolute_public_url(&headers, &public_id),
            items,
            total_items,
            page_start,
            has_next_page: page_start + ITEMS_PER_PAGE < total_items,
            next_page_start: page_start + ITEMS_PER_PAGE,
            has_previous_page: page_start > 0,
            previous_page_start: page_start.saturating_sub(ITEMS_PER_PAGE),
        },
        display_name,
        csrf: URL_SAFE_NO_PAD.encode(csrf),
        availability_reopened: page.availability_reopened.as_deref() == Some("1"),
    })
}

fn absolute_public_url(headers: &HeaderMap, public_id: &[u8]) -> String {
    let path = format!("/w/{}", URL_SAFE_NO_PAD.encode(public_id));
    let Some(host) = headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return path;
    };
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| *value == "http" || *value == "https")
        .unwrap_or("http");
    format!("{scheme}://{host}{path}")
}

#[derive(Deserialize)]
struct NewWishlist {
    title: String,
    description: String,
    csrf: String,
}
async fn create_wishlist(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(input): Form<NewWishlist>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&input.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > 160 || input.description.chars().count() > 5000 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut public_id = [0u8; 32];
    OsRng.fill_bytes(&mut public_id);
    let created_id = match sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO wishlists (owner_id, public_id, title, description) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(user_id)
    .bind(public_id.as_slice())
    .bind(title)
    .bind(input.description.trim())
    .fetch_one(&state.pool)
    .await
    {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    Redirect::to(&format!("/account/wishlists/{created_id}")).into_response()
}

#[derive(Deserialize)]
struct UpdateWishlist {
    title: String,
    description: String,
    likes: String,
    dislikes: String,
    visibility: String,
    password: String,
    csrf: String,
}

async fn update_wishlist(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Form(input): Form<UpdateWishlist>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&input.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let title = input.title.trim();
    if title.is_empty()
        || title.chars().count() > 160
        || input.description.chars().count() > 5000
        || input.likes.chars().count() > 200
        || input.dislikes.chars().count() > 200
        || !["public", "password"].contains(&input.visibility.as_str())
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let current = sqlx::query_scalar::<_, Option<String>>(
        "SELECT password_hash FROM wishlists WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await;
    let Ok(Some(current_hash)) = current else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let password_hash = if input.visibility == "public" {
        None
    } else if input.password.is_empty() {
        if current_hash.is_none() {
            return StatusCode::BAD_REQUEST.into_response();
        }
        current_hash
    } else {
        if input.password.len() < 8 || input.password.len() > 1024 {
            return (
                StatusCode::BAD_REQUEST,
                "Passwords must be at least 8 characters.",
            )
                .into_response();
        }
        let salt = SaltString::generate(&mut PasswordOsRng);
        match Argon2::default().hash_password(input.password.as_bytes(), &salt) {
            Ok(hash) => Some(hash.to_string()),
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    };
    match sqlx::query(
        "UPDATE wishlists SET title = $1, description = $2, likes = $3, dislikes = $4, access_mode = $5::wishlist_access_mode, password_hash = $6, updated_at = now() WHERE id = $7 AND owner_id = $8",
    )
    .bind(title)
    .bind(input.description.trim())
    .bind(input.likes.trim())
    .bind(input.dislikes.trim())
    .bind(&input.visibility)
    .bind(password_hash)
    .bind(id)
    .bind(user_id)
    .execute(&state.pool)
    .await
    {
        Ok(result) if result.rows_affected() == 1 => {
            let _ = sqlx::query("DELETE FROM wishlist_access_sessions WHERE wishlist_id = $1")
                .bind(id).execute(&state.pool).await;
            Redirect::to(&format!("/account/wishlists/{id}")).into_response()
        }
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct CsrfForm {
    csrf: String,
    start: Option<usize>,
}
async fn delete_wishlist(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match sqlx::query("UPDATE wishlists SET deleted_at = now() WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL")
        .bind(id).bind(user_id).execute(&state.pool).await {
        Ok(_) => Redirect::to("/account/wishlists").into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct NewItem {
    name: String,
    description: String,
    quantity: i32,
    unlimited: Option<String>,
    renewal_months: Option<String>,
    price: String,
    currency: String,
    product_url: String,
    csrf: String,
    start: Option<usize>,
}

struct ParsedItem {
    form: NewItem,
    photo: Option<(String, Vec<u8>)>,
    remove_photo: bool,
}

async fn parse_item_multipart(mut multipart: Multipart) -> Result<ParsedItem, ()> {
    let mut values = HashMap::<String, String>::new();
    let mut photo = None;
    while let Some(field) = multipart.next_field().await.map_err(|_| ())? {
        let name = field.name().ok_or(())?.to_owned();
        if name == "photo" {
            if field.file_name().is_some() {
                let bytes = field.bytes().await.map_err(|_| ())?;
                if !bytes.is_empty() {
                    if bytes.len() > 5 * 1024 * 1024 {
                        return Err(());
                    }
                    let ext = validate_image(&bytes).ok_or(())?;
                    photo = Some((ext.to_owned(), bytes.to_vec()));
                }
            } else {
                let _ = field.bytes().await.map_err(|_| ())?;
            }
        } else {
            let value = field.text().await.map_err(|_| ())?;
            values.insert(name, value);
        }
    }
    let take = |name: &str| values.get(name).cloned().unwrap_or_default();
    let quantity = take("quantity").parse().map_err(|_| ())?;
    let start = values.get("start").and_then(|s| s.parse().ok());
    let remove_photo = take("remove_photo") == "yes";
    Ok(ParsedItem {
        form: NewItem {
            name: take("name"),
            description: take("description"),
            quantity,
            unlimited: values.get("unlimited").cloned(),
            renewal_months: values.get("renewal_months").cloned(),
            price: take("price"),
            currency: take("currency"),
            product_url: take("product_url"),
            csrf: take("csrf"),
            start,
        },
        photo,
        remove_photo,
    })
}

fn validate_image(bytes: &[u8]) -> Option<&'static str> {
    use std::io::Cursor;
    let (format, extension) = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        (image::ImageFormat::Jpeg, "jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (image::ImageFormat::Png, "png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        (image::ImageFormat::WebP, "webp")
    } else {
        return None;
    };
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok().map(|_| extension)
}

async fn store_photo(
    path: &std::path::Path,
    photo: &(String, Vec<u8>),
) -> Result<String, std::io::Error> {
    let key = format!("{}.{}", Uuid::new_v4(), photo.0);
    tokio::fs::write(path.join(&key), &photo.1).await?;
    Ok(key)
}

async fn item_image(
    State(state): State<AppState>,
    Path((public_id, item_id)): Path<(String, Uuid)>,
    headers: HeaderMap,
) -> Response {
    let Ok(public_bytes) = URL_SAFE_NO_PAD.decode(public_id.as_bytes()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if public_bytes.len() != 32 {
        return StatusCode::NOT_FOUND.into_response();
    }
    let record = sqlx::query_as::<_, (Uuid, Uuid, String, Option<String>)>(
        "SELECT w.id, w.owner_id, w.access_mode::text, i.image_key FROM wishlists w JOIN wishlist_items i ON i.wishlist_id=w.id WHERE w.public_id=$1 AND w.deleted_at IS NULL AND i.id=$2",
    ).bind(&public_bytes).bind(item_id).fetch_optional(&state.pool).await;
    let Ok(Some((wishlist_id, owner_id, access, Some(key)))) = record else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let owner = authenticated_user(&state.pool, &headers)
        .await
        .is_some_and(|(user_id, _)| user_id == owner_id);
    if access == "password"
        && !owner
        && !has_wishlist_access(&state.pool, &headers, wishlist_id).await
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let bytes = match tokio::fs::read(state.image_storage_path.join(&key)).await {
        Ok(bytes) => bytes,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let content_type = if key.ends_with(".jpg") {
        "image/jpeg"
    } else if key.ends_with(".png") {
        "image/png"
    } else {
        "image/webp"
    };
    ([(axum::http::header::CONTENT_TYPE, content_type)], bytes).into_response()
}

async fn create_item(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    multipart: Multipart,
) -> Response {
    let Ok(parsed) = parse_item_multipart(multipart).await else {
        return (
            StatusCode::BAD_REQUEST,
            "Use a JPG, PNG or WebP image up to 5 MB.",
        )
            .into_response();
    };
    let input = parsed.form;
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&input.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let name = input.name.trim();
    if name.is_empty()
        || name.chars().count() > 200
        || input.description.chars().count() > 5000
        || !(1..=100000).contains(&input.quantity)
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(renewal_months) = parse_renewal_months(input.renewal_months.as_deref()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let currency = input.currency.trim().to_ascii_uppercase();
    let Some(price_minor) = parse_price(&input.price, &currency) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if !valid_currency(&currency) || !valid_product_url(&input.product_url) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let product_url = optional_trimmed(&input.product_url);
    let image_key = match parsed.photo.as_ref() {
        Some(photo) => match store_photo(&state.image_storage_path, photo).await {
            Ok(key) => Some(key),
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        None => None,
    };
    let result = sqlx::query("INSERT INTO wishlist_items (wishlist_id, name, description, price_minor, currency, product_url, image_key, max_quantity, is_unlimited, renewal_months, sort_order) SELECT id, $3, $4, $5, $6, $7, $8, $9, $10, $11, COALESCE((SELECT MAX(sort_order) + 1 FROM wishlist_items WHERE wishlist_id = $1), 0) FROM wishlists WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL")
        .bind(id).bind(user_id).bind(name).bind(input.description.trim()).bind(price_minor).bind(currency).bind(product_url).bind(&image_key).bind(input.quantity).bind(input.unlimited.is_some()).bind(renewal_months).execute(&state.pool).await;
    match result {
        Ok(result) if result.rows_affected() == 1 => {
            let count = sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM wishlist_items WHERE wishlist_id = $1",
            )
            .bind(id)
            .fetch_one(&state.pool)
            .await
            .unwrap_or(1)
            .max(1) as usize;
            let start = count.saturating_sub(1) / 6 * 6;
            Redirect::to(&format!("/account/wishlists/{id}?start={start}")).into_response()
        }
        Ok(_) => {
            if let Some(key) = image_key {
                let _ = tokio::fs::remove_file(state.image_storage_path.join(key)).await;
            }
            StatusCode::NOT_FOUND.into_response()
        }
        Err(_) => {
            if let Some(key) = image_key {
                let _ = tokio::fs::remove_file(state.image_storage_path.join(key)).await;
            }
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn parse_price(value: &str, currency: &str) -> Option<Option<i64>> {
    let value = value.trim();
    if value.is_empty() {
        return Some(None);
    }
    let exponent = Currency::from_code(currency)?.exponent().unwrap_or(2) as usize;
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || whole.starts_with('-')
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction.len() > exponent
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let pounds: i64 = whole.parse().ok()?;
    let scale = 10i64.checked_pow(exponent as u32)?;
    let fractional: i64 = if fraction.is_empty() {
        0
    } else {
        fraction.parse().ok()?
    };
    let padded = fractional.checked_mul(10i64.checked_pow((exponent - fraction.len()) as u32)?)?;
    pounds.checked_mul(scale)?.checked_add(padded).map(Some)
}

fn parse_renewal_months(value: Option<&str>) -> Option<Option<i32>> {
    match value.unwrap_or_default() {
        "" => Some(None),
        "6" => Some(Some(6)),
        "12" => Some(Some(12)),
        _ => None,
    }
}

fn minor_to_input(value: i64, currency: &str) -> String {
    let exponent = Currency::from_code(currency)
        .and_then(Currency::exponent)
        .unwrap_or(2) as usize;
    if exponent == 0 {
        return value.to_string();
    }
    let scale = 10i64.pow(exponent as u32);
    format!(
        "{}.{:0width$}",
        value / scale,
        value % scale,
        width = exponent
    )
}

fn format_price(value: i64, currency: &str) -> String {
    let amount = minor_to_input(value, currency);
    match Currency::from_code(currency) {
        Some(currency) => format!("{}{}", currency.symbol(), amount),
        None => format!("{currency} {amount}"),
    }
}

fn valid_currency(value: &str) -> bool {
    Currency::from_code(value).is_some()
}

fn optional_trimmed(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn valid_product_url(value: &str) -> bool {
    let value = value.trim();
    value.is_empty()
        || url::Url::parse(value).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

async fn update_item(
    State(state): State<AppState>,
    Path((wishlist_id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    multipart: Multipart,
) -> Response {
    let Ok(parsed) = parse_item_multipart(multipart).await else {
        return (
            StatusCode::BAD_REQUEST,
            "Use a JPG, PNG or WebP image up to 5 MB.",
        )
            .into_response();
    };
    let input = parsed.form;
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&input.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let name = input.name.trim();
    if name.is_empty()
        || name.chars().count() > 200
        || input.description.chars().count() > 5000
        || !(1..=100000).contains(&input.quantity)
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(renewal_months) = parse_renewal_months(input.renewal_months.as_deref()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let currency = input.currency.trim().to_ascii_uppercase();
    let Some(price_minor) = parse_price(&input.price, &currency) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if !valid_currency(&currency) || !valid_product_url(&input.product_url) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let old_key = sqlx::query_scalar::<_, Option<String>>(
        "SELECT i.image_key FROM wishlist_items i JOIN wishlists w ON w.id=i.wishlist_id WHERE i.id=$1 AND i.wishlist_id=$2 AND w.owner_id=$3 AND w.deleted_at IS NULL",
    ).bind(item_id).bind(wishlist_id).bind(user_id).fetch_optional(&state.pool).await;
    let Ok(Some(old_key)) = old_key else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let replacement = match parsed.photo.as_ref() {
        Some(photo) => match store_photo(&state.image_storage_path, photo).await {
            Ok(key) => Some(key),
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        None => None,
    };
    let change_image = replacement.is_some() || parsed.remove_photo;
    let resulting_key = replacement.clone();
    let result = sqlx::query(
        "UPDATE wishlist_items i SET name=$1, description=$2, price_minor=$3, currency=$4, product_url=$5, max_quantity=$6, is_unlimited=$7, renewal_months=$8, image_key=CASE WHEN $9 THEN $10 ELSE i.image_key END, updated_at=now() FROM wishlists w WHERE i.id=$11 AND i.wishlist_id=$12 AND w.id=i.wishlist_id AND w.owner_id=$13 AND w.deleted_at IS NULL",
    ).bind(name).bind(input.description.trim()).bind(price_minor).bind(currency).bind(optional_trimmed(&input.product_url))
        .bind(input.quantity).bind(input.unlimited.is_some()).bind(renewal_months).bind(change_image).bind(resulting_key.as_deref()).bind(item_id).bind(wishlist_id).bind(user_id)
        .execute(&state.pool).await;
    match result {
        Ok(result) if result.rows_affected() == 1 => {
            if change_image && let Some(key) = old_key {
                let _ = tokio::fs::remove_file(state.image_storage_path.join(key)).await;
            }
            let start = input.start.unwrap_or(0) / 6 * 6;
            Redirect::to(&format!("/account/wishlists/{wishlist_id}?start={start}")).into_response()
        }
        Ok(_) => {
            if let Some(key) = replacement {
                let _ = tokio::fs::remove_file(state.image_storage_path.join(key)).await;
            }
            StatusCode::NOT_FOUND.into_response()
        }
        Err(_) => {
            if let Some(key) = replacement {
                let _ = tokio::fs::remove_file(state.image_storage_path.join(key)).await;
            }
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[derive(Deserialize)]
struct OrderForm {
    direction: String,
    csrf: String,
    start: Option<usize>,
}
async fn reorder_item(
    State(state): State<AppState>,
    Path((wishlist_id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Form(form): Form<OrderForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !["up", "down"].contains(&form.direction.as_str()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let owns_list = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM wishlists WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL)",
    )
    .bind(wishlist_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await;
    if !matches!(owns_list, Ok(true)) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut item_ids = match sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM wishlist_items WHERE wishlist_id = $1 ORDER BY sort_order, id FOR UPDATE",
    )
    .bind(wishlist_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(ids) => ids,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(index) = item_ids.iter().position(|id| *id == item_id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let adjacent = if form.direction == "up" {
        index.checked_sub(1)
    } else if index + 1 < item_ids.len() {
        Some(index + 1)
    } else {
        None
    };
    if let Some(adjacent) = adjacent {
        item_ids.swap(index, adjacent);
        for (order, id) in item_ids.iter().enumerate() {
            if sqlx::query("UPDATE wishlist_items SET sort_order = $1, updated_at = now() WHERE id = $2 AND wishlist_id = $3")
                .bind(order as i32)
                .bind(id)
                .bind(wishlist_id)
                .execute(&mut *tx)
                .await
                .is_err()
            {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    }
    match tx.commit().await {
        Ok(()) => {
            let start = form.start.unwrap_or(0) / 6 * 6;
            Redirect::to(&format!("/account/wishlists/{wishlist_id}?start={start}")).into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn delete_item(
    State(state): State<AppState>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let image_key = sqlx::query_scalar::<_, Option<String>>(
        "SELECT i.image_key FROM wishlist_items i JOIN wishlists w ON w.id=i.wishlist_id WHERE i.id=$1 AND i.wishlist_id=$2 AND w.owner_id=$3 AND w.deleted_at IS NULL",
    ).bind(item_id).bind(id).bind(user_id).fetch_optional(&state.pool).await;
    let result = sqlx::query("DELETE FROM wishlist_items i USING wishlists w WHERE i.id = $1 AND i.wishlist_id = w.id AND w.id = $2 AND w.owner_id = $3")
        .bind(item_id).bind(id).bind(user_id).execute(&state.pool).await;
    match result {
        Ok(result) if result.rows_affected() == 1 => {
            if let Ok(Some(Some(key))) = image_key {
                let _ = tokio::fs::remove_file(state.image_storage_path.join(key)).await;
            }
            let start = form.start.unwrap_or(0) / 6 * 6;
            Redirect::to(&format!("/account/wishlists/{id}?start={start}")).into_response()
        }
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct ReopenAvailabilityForm {
    csrf: String,
    confirmation: Option<String>,
    start: Option<usize>,
}

async fn reopen_item_availability(
    State(state): State<AppState>,
    Path((wishlist_id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Form(form): Form<ReopenAvailabilityForm>,
) -> Response {
    let Some((user_id, csrf)) = authenticated_user(&state.pool, &headers).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !check_csrf_value(&form.csrf, &csrf) || form.confirmation.as_deref() != Some("yes") {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let owns_item = sqlx::query_scalar::<_, bool>(
        r#"SELECT EXISTS(
             SELECT 1 FROM wishlist_items i
             JOIN wishlists w ON w.id = i.wishlist_id
             WHERE i.id = $1 AND w.id = $2 AND w.owner_id = $3
               AND w.deleted_at IS NULL
             FOR UPDATE OF i
           )"#,
    )
    .bind(item_id)
    .bind(wishlist_id)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await;
    if !matches!(owns_item, Ok(true)) {
        return StatusCode::NOT_FOUND.into_response();
    }

    // Aged-out recurring claims remain valid and manageable; only claims that
    // currently count against availability are invalidated.
    let revoked_links = match sqlx::query_as::<_, (Vec<u8>, Vec<u8>)>(
        r#"SELECT c.token_hash, w.public_id FROM claims c
           JOIN wishlist_items i ON i.id = c.item_id
           JOIN wishlists w ON w.id = i.wishlist_id
           WHERE i.id = $1
             AND (i.renewal_months IS NULL OR c.created_at >=
                  now() - make_interval(months => i.renewal_months))"#,
    )
    .bind(item_id)
    .fetch_all(&mut *tx)
    .await
    {
        Ok(hashes) => hashes,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    if sqlx::query(
        r#"DELETE FROM claims c USING wishlist_items i
           WHERE c.item_id = i.id AND i.id = $1
             AND (i.renewal_months IS NULL OR c.created_at >=
                  now() - make_interval(months => i.renewal_months))"#,
    )
    .bind(item_id)
    .execute(&mut *tx)
    .await
    .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    for (hash, public_id) in revoked_links {
        if sqlx::query(
            "INSERT INTO revoked_claim_links (token_hash, public_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(hash)
        .bind(public_id)
        .execute(&mut *tx)
        .await
        .is_err()
        {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    if tx.commit().await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let start = form.start.unwrap_or(0) / 6 * 6;
    Redirect::to(&format!(
        "/account/wishlists/{wishlist_id}?start={start}&availability_reopened=1"
    ))
    .into_response()
}

async fn public_wishlist(
    State(state): State<AppState>,
    Path(public_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Ok(public_bytes) = URL_SAFE_NO_PAD.decode(public_id.as_bytes()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if public_bytes.len() != 32 {
        return StatusCode::NOT_FOUND.into_response();
    }
    let wishlist = sqlx::query_as::<_, (Uuid, Uuid, String, String, String, String, String, String)>(
        "SELECT w.id, w.owner_id, w.title, w.description, w.likes, w.dislikes, w.access_mode::text, u.display_name FROM wishlists w JOIN users u ON u.id = w.owner_id WHERE w.public_id = $1 AND w.deleted_at IS NULL",
    ).bind(&public_bytes).fetch_optional(&state.pool).await;
    let Ok(Some((wishlist_id, owner_id, title, description, likes, dislikes, access, owner_name))) =
        wishlist
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let is_owner = authenticated_user(&state.pool, &headers)
        .await
        .is_some_and(|(user_id, _)| user_id == owner_id);
    if access == "password"
        && !is_owner
        && !has_wishlist_access(&state.pool, &headers, wishlist_id).await
    {
        return render(WishlistPasswordTemplate {
            title,
            owner_name,
            public_id,
            error: String::new(),
        });
    }
    let rows = if is_owner {
        // The owner query does not reference the claims table.
        sqlx::query_as::<_, (Uuid, String, String, i32, bool, Option<i64>, Option<i64>, String, Option<String>, Option<i32>, Option<String>)>(
            "SELECT id, name, description, max_quantity, is_unlimited, NULL::BIGINT, price_minor, currency, product_url, renewal_months, image_key FROM wishlist_items WHERE wishlist_id = $1 ORDER BY sort_order, id",
        ).bind(wishlist_id).fetch_all(&state.pool).await
    } else {
        sqlx::query_as::<
            _,
            (
                Uuid,
                String,
                String,
                i32,
                bool,
                Option<i64>,
                Option<i64>,
                String,
                Option<String>,
                Option<i32>,
                Option<String>,
            ),
        >(
            r#"SELECT i.id, i.name, i.description, i.max_quantity, i.is_unlimited,
                      COALESCE((SELECT SUM(c.quantity) FROM claims c WHERE c.item_id = i.id
                         AND (i.renewal_months IS NULL OR c.created_at >=
                              now() - make_interval(months => i.renewal_months))), 0),
                      i.price_minor, i.currency, i.product_url, i.renewal_months, i.image_key
               FROM wishlist_items i WHERE i.wishlist_id = $1 ORDER BY i.sort_order, i.id"#,
        )
        .bind(wishlist_id)
        .fetch_all(&state.pool)
        .await
    };
    let Ok(rows) = rows else {
        tracing::error!("failed to load public wishlist items");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let items = rows
        .into_iter()
        .map(
            |(
                id,
                name,
                description,
                requested,
                unlimited,
                claimed,
                price_minor,
                currency,
                product_url,
                renewal_months,
                image_key,
            )| PublicItem {
                id,
                name,
                description,
                requested,
                unlimited,
                renewal_months,
                product_url,
                price_display: price_minor.map(|amount| format_price(amount, &currency)),
                image_url: image_key
                    .map(|_| format!("/w/{}/items/{id}/photo", URL_SAFE_NO_PAD.encode(&public_id))),
                remaining: if is_owner || unlimited {
                    None
                } else {
                    Some((requested as i64 - claimed.unwrap_or(0)).max(0) as i32)
                },
            },
        )
        .collect();
    let vault = claim_vault_id(&state.pool, &headers).await;
    let my_claims = if !is_owner {
        if let Some(vault_id) = vault {
            sqlx::query_as::<_, (Uuid, String, i32)>(
                "SELECT c.id, i.name, c.quantity FROM claims c JOIN wishlist_items i ON i.id=c.item_id WHERE c.vault_id=$1 AND i.wishlist_id=$2 ORDER BY c.created_at DESC",
            ).bind(vault_id).bind(wishlist_id).fetch_all(&state.pool).await.unwrap_or_default()
                .into_iter().map(|(id,item_name,quantity)| SavedClaim{id,item_name,quantity}).collect()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    render(PublicWishlistTemplate {
        title,
        description,
        likes,
        dislikes,
        owner_name,
        items,
        public_id,
        error: String::new(),
        owner_view: is_owner,
        my_claims,
        released: query.get("released").is_some_and(|value| value == "1"),
        claim_saved: query.get("claimed").is_some_and(|value| value == "1"),
    })
}

async fn create_claim(
    State(state): State<AppState>,
    Path(public_id): Path<String>,
    headers: HeaderMap,
    connect: ClientAddress,
    Form(form): Form<ClaimForm>,
) -> Response {
    let source = source_key(connect);
    if !within_rate_limit(
        &state.rate_limiter,
        &form.item_id.to_string(),
        &source,
        60,
        Duration::from_secs(60),
    ) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Please wait before trying again.",
        )
            .into_response();
    }
    if form.quantity < 1 || form.quantity > 1000 {
        return (StatusCode::BAD_REQUEST, "Choose a valid quantity.").into_response();
    }
    let Ok(public_bytes) = URL_SAFE_NO_PAD.decode(public_id.as_bytes()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if public_bytes.len() != 32 {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !has_public_access(&state.pool, &headers, &public_bytes).await {
        return StatusCode::FORBIDDEN.into_response();
    }

    // Serialize claims for an item by locking its row before reading claims.
    // This prevents concurrent transactions from overselling limited items.
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let item = sqlx::query_as::<_, (i32, bool, Option<i32>, Uuid, Uuid, String)>(
        r#"SELECT i.max_quantity, i.is_unlimited, i.renewal_months,
                  w.owner_id, w.id, w.access_mode::text
           FROM wishlist_items i JOIN wishlists w ON w.id = i.wishlist_id
           WHERE i.id = $1 AND w.public_id = $2 AND w.deleted_at IS NULL
             FOR UPDATE OF w, i"#,
    )
    .bind(form.item_id)
    .bind(&public_bytes)
    .fetch_optional(&mut *tx)
    .await;
    let Ok(Some((maximum, unlimited, renewal_months, owner_id, wishlist_id, access_mode))) = item
    else {
        let _ = tx.rollback().await;
        return StatusCode::NOT_FOUND.into_response();
    };
    if authenticated_user(&state.pool, &headers)
        .await
        .is_some_and(|(id, _)| id == owner_id)
    {
        let _ = tx.rollback().await;
        return (
            StatusCode::FORBIDDEN,
            "Wishlist owners cannot claim their own items.",
        )
            .into_response();
    }
    if access_mode == "password" {
        let allowed = if let Some(token) = cookie_value(&headers, &access_cookie_name(wishlist_id))
        {
            if let Ok(secret) = URL_SAFE_NO_PAD.decode(token) {
                if secret.len() != 32 {
                    false
                } else {
                    let hash = Sha256::digest(secret).to_vec();
                    // The lock on the wishlist row prevents visibility changes
                    // until this transaction completes.
                    sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS(SELECT 1 FROM wishlist_access_sessions WHERE wishlist_id = $1 AND token_hash = $2 AND expires_at > now())",
                ).bind(wishlist_id).bind(hash).fetch_one(&mut *tx).await.unwrap_or(false)
                }
            } else {
                false
            }
        } else {
            false
        };
        if !allowed {
            let _ = tx.rollback().await;
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    if !unlimited {
        let claimed: i64 = match sqlx::query_scalar(
            r#"SELECT COALESCE(SUM(quantity), 0)::BIGINT FROM claims
               WHERE item_id = $1 AND ($2::INTEGER IS NULL OR created_at >=
                    now() - make_interval(months => $2))"#,
        )
        .bind(form.item_id)
        .bind(renewal_months)
        .fetch_one(&mut *tx)
        .await
        {
            Ok(n) => n,
            Err(_) => {
                let _ = tx.rollback().await;
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };
        if claimed + i64::from(form.quantity) > i64::from(maximum) {
            let _ = tx.rollback().await;
            return (
                StatusCode::CONFLICT,
                "There are not enough units remaining.",
            )
                .into_response();
        }
    }
    let vault = claim_vault_id(&state.pool, &headers).await;
    let mut new_vault = None;
    let vault_id = if let Some(id) = vault {
        id
    } else {
        let mut credential = [0u8; 32];
        OsRng.fill_bytes(&mut credential);
        let hash = Sha256::digest(credential).to_vec();
        match sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO claim_vaults(token_hash) VALUES($1) RETURNING id",
        )
        .bind(hash)
        .fetch_one(&mut *tx)
        .await
        {
            Ok(id) => {
                new_vault = Some(URL_SAFE_NO_PAD.encode(credential));
                id
            }
            Err(_) => {
                let _ = tx.rollback().await;
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    };
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    let hash: Vec<u8> = Sha256::digest(secret).to_vec();
    if sqlx::query(
        "INSERT INTO claims (item_id, quantity, token_hash, vault_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(form.item_id)
    .bind(form.quantity)
    .bind(hash)
    .bind(vault_id)
    .execute(&mut *tx)
    .await
    .is_err()
        || tx.commit().await.is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Redirect::to(&format!("/w/{public_id}?claimed=1")).into_response();
    if let Some(credential) = new_vault {
        response.headers_mut().insert(axum::http::header::SET_COOKIE, HeaderValue::from_str(&format!("wishlist_claim_vault={credential}; Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=31536000")).unwrap());
    }
    response
}

async fn claim_vault_id(pool: &PgPool, headers: &HeaderMap) -> Option<Uuid> {
    let token = cookie_value(headers, "wishlist_claim_vault")?;
    let secret = URL_SAFE_NO_PAD.decode(token.as_bytes()).ok()?;
    if secret.len() != 32 {
        return None;
    }
    sqlx::query_scalar("SELECT id FROM claim_vaults WHERE token_hash=$1")
        .bind(Sha256::digest(secret).to_vec())
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
}

async fn release_vault_claim(
    State(state): State<AppState>,
    Path((public_id, claim_id)): Path<(String, Uuid)>,
    headers: HeaderMap,
) -> Response {
    if !request_is_same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(vault_id) = claim_vault_id(&state.pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let result = sqlx::query("DELETE FROM claims c USING wishlist_items i, wishlists w WHERE c.id=$1 AND c.vault_id=$2 AND i.id=c.item_id AND w.id=i.wishlist_id AND w.public_id=$3")
        .bind(claim_id).bind(vault_id).bind(URL_SAFE_NO_PAD.decode(&public_id).unwrap_or_default()).execute(&state.pool).await;
    match result {
        Ok(r) if r.rows_affected() == 1 => {
            Redirect::to(&format!("/w/{public_id}?released=1")).into_response()
        }
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn request_is_same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers
        .get(axum::http::header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| url::Url::parse(value).ok())
    else {
        return false;
    };
    if !matches!(origin.scheme(), "http" | "https")
        || !origin.username().is_empty()
        || origin.password().is_some()
        || origin.path() != "/"
        || origin.query().is_some()
        || origin.fragment().is_some()
    {
        return false;
    }
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(axum::http::header::HOST))
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim);
    let Some(host) = host else {
        return false;
    };
    let Ok(request_url) = url::Url::parse(&format!("{}://{}", origin.scheme(), host)) else {
        return false;
    };
    let proto_matches = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .is_none_or(|proto| proto.trim().eq_ignore_ascii_case(origin.scheme()));
    proto_matches
        && origin.host_str() == request_url.host_str()
        && origin.port_or_known_default() == request_url.port_or_known_default()
}

#[derive(Deserialize)]
struct WishlistPasswordForm {
    password: String,
}

async fn verify_wishlist_password(
    State(state): State<AppState>,
    Path(public_id): Path<String>,
    connect: ClientAddress,
    Form(form): Form<WishlistPasswordForm>,
) -> Response {
    let source = source_key(connect);
    if !within_rate_limit(
        &state.rate_limiter,
        &public_id,
        &source,
        10,
        Duration::from_secs(900),
    ) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Please wait before trying again.",
        )
            .into_response();
    }
    let Ok(public_bytes) = URL_SAFE_NO_PAD.decode(public_id.as_bytes()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if public_bytes.len() != 32 || form.password.len() > 1024 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let result = sqlx::query_as::<_, (Uuid, String, Option<String>, String)>(
        "SELECT w.id, w.title, w.password_hash, u.display_name FROM wishlists w JOIN users u ON u.id = w.owner_id WHERE w.public_id = $1 AND w.access_mode = 'password' AND w.deleted_at IS NULL",
    ).bind(&public_bytes).fetch_optional(&state.pool).await;
    let Ok(Some((wishlist_id, title, Some(encoded), owner_name))) = result else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let verified = PasswordHash::new(&encoded).ok().is_some_and(|hash| {
        Argon2::default()
            .verify_password(form.password.as_bytes(), &hash)
            .is_ok()
    });
    if !verified {
        return render(WishlistPasswordTemplate {
            title,
            owner_name,
            public_id,
            error: "That password was not correct.".to_owned(),
        });
    }
    let mut secret = [0u8; 32];
    OsRng.fill_bytes(&mut secret);
    let token = URL_SAFE_NO_PAD.encode(secret);
    let hash = Sha256::digest(secret).to_vec();
    if sqlx::query("INSERT INTO wishlist_access_sessions (wishlist_id, token_hash, expires_at) VALUES ($1, $2, now() + interval '24 hours')")
        .bind(wishlist_id).bind(hash).execute(&state.pool).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Redirect::to(&format!("/w/{public_id}")).into_response();
    let cookie_name = access_cookie_name(wishlist_id);
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{cookie_name}={token}; Path=/; HttpOnly; SameSite=Lax; Secure"
        ))
        .unwrap(),
    );
    response
}

fn access_cookie_name(wishlist_id: Uuid) -> String {
    format!("wishlist_access_{}", wishlist_id.simple())
}

async fn has_wishlist_access(pool: &PgPool, headers: &HeaderMap, wishlist_id: Uuid) -> bool {
    let Some(token) = cookie_value(headers, &access_cookie_name(wishlist_id)) else {
        return false;
    };
    let Ok(secret) = URL_SAFE_NO_PAD.decode(token.as_bytes()) else {
        return false;
    };
    if secret.len() != 32 {
        return false;
    }
    let hash = Sha256::digest(secret).to_vec();
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM wishlist_access_sessions WHERE wishlist_id = $1 AND token_hash = $2 AND expires_at > now())",
    ).bind(wishlist_id).bind(hash).fetch_one(pool).await.unwrap_or(false)
}

async fn has_public_access(pool: &PgPool, headers: &HeaderMap, public_id: &[u8]) -> bool {
    match sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id, access_mode::text FROM wishlists WHERE public_id = $1 AND deleted_at IS NULL",
    )
    .bind(public_id)
    .fetch_optional(pool)
    .await
    {
        Ok(Some((_, mode))) if mode == "public" => true,
        Ok(Some((id, _))) => has_wishlist_access(pool, headers, id).await,
        _ => false,
    }
}

async fn manage_claim(State(state): State<AppState>, Path(token): Path<String>) -> Response {
    let Some(hash) = claim_hash(&token) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match sqlx::query_as::<_, (String, i32)>(
        "SELECT i.name, c.quantity FROM claims c JOIN wishlist_items i ON i.id = c.item_id WHERE c.token_hash = $1",
    ).bind(&hash).fetch_optional(&state.pool).await {
        Ok(Some((item_name, quantity))) => render(ClaimManageTemplate { item_name, quantity, token }),
        Ok(None) => {
            let revoked = sqlx::query_scalar::<_, Vec<u8>>(
                "SELECT public_id FROM revoked_claim_links WHERE token_hash = $1",
            )
            .bind(&hash)
            .fetch_one(&state.pool)
            .await;
            match revoked {
                Ok(public_id) => render(InactiveClaimTemplate {
                    public_id: URL_SAFE_NO_PAD.encode(public_id),
                }),
                Err(sqlx::Error::RowNotFound) => StatusCode::NOT_FOUND.into_response(),
                Err(error) => {
                    tracing::error!(?error, "revoked claim lookup failed");
                    StatusCode::INTERNAL_SERVER_ERROR.into_response()
                }
            }
        }
        Err(error) => {
            tracing::error!(?error, "claim lookup failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn release_claim(State(state): State<AppState>, Path(token): Path<String>) -> Response {
    let Some(hash) = claim_hash(&token) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match sqlx::query("DELETE FROM claims WHERE token_hash = $1")
        .bind(hash)
        .execute(&state.pool)
        .await
    {
        Ok(result) if result.rows_affected() == 1 => Redirect::to("/").into_response(),
        Ok(_) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::error!(?error, "claim release failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn claim_hash(token: &str) -> Option<Vec<u8>> {
    let decoded = URL_SAFE_NO_PAD.decode(token.as_bytes()).ok()?;
    if decoded.len() != 32 {
        return None;
    }
    Some(Sha256::digest(decoded).to_vec())
}

fn render<T: Template>(template: T) -> Response {
    match template.render() {
        Ok(html) => (StatusCode::OK, Html(html)).into_response(),
        Err(error) => {
            tracing::error!(?error, "template rendering failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn home() -> Response {
    match HomeTemplate.render() {
        Ok(page) => (StatusCode::OK, Html(page)).into_response(),
        Err(error) => {
            tracing::error!(?error, "failed to render home page");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn live() -> impl IntoResponse {
    (
        StatusCode::OK,
        [("content-type", "text/plain; charset=utf-8")],
        "ok",
    )
}

async fn robots() -> impl IntoResponse {
    (
        [("content-type", "text/plain; charset=utf-8")],
        "User-agent: *\nDisallow: /\n",
    )
}

async fn ready(State(state): State<AppState>) -> impl IntoResponse {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => (
            StatusCode::OK,
            [("content-type", "text/plain; charset=utf-8")],
            "ready",
        ),
        Err(error) => {
            tracing::error!(?error, "readiness check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                [("content-type", "text/plain; charset=utf-8")],
                "unavailable",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    #[test]
    fn claim_release_origin_check_handles_default_ports_and_reverse_proxies() {
        let mut headers = HeaderMap::new();
        headers.insert("origin", "https://wishlist.example".parse().unwrap());
        headers.insert("host", "wishlist.example:443".parse().unwrap());
        assert!(request_is_same_origin(&headers));

        headers.insert("host", "wishlist.internal:8080".parse().unwrap());
        headers.insert("x-forwarded-host", "wishlist.example".parse().unwrap());
        headers.insert("x-forwarded-proto", "https".parse().unwrap());
        assert!(request_is_same_origin(&headers));

        headers.insert("origin", "https://attacker.example".parse().unwrap());
        assert!(!request_is_same_origin(&headers));
    }

    #[tokio::test]
    async fn home_page_is_server_rendered_and_discourages_indexing() {
        let app = Router::new()
            .route("/", get(home))
            .layer(axum::middleware::map_response(
                |mut response: Response| async move {
                    response
                        .headers_mut()
                        .insert("x-robots-tag", "noindex, nofollow".parse().unwrap());
                    response
                },
            ));
        let response = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["x-robots-tag"], "noindex, nofollow");
        let body = http_body_util::BodyExt::collect(response.into_body())
            .await
            .unwrap()
            .to_bytes();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(html.contains("<h1>Gift ideas, shared with a link.</h1>"));
        assert!(html.contains("name=\"robots\""));
    }

    #[test]
    fn price_parser_rejects_ambiguous_or_negative_values() {
        assert_eq!(parse_price("12.3", "GBP"), Some(Some(1230)));
        assert_eq!(parse_price("100", "JPY"), Some(Some(100)));
        assert_eq!(parse_price("1.25", "KWD"), Some(Some(1250)));
        assert_eq!(parse_price("0", "GBP"), Some(Some(0)));
        assert_eq!(parse_price("", "GBP"), Some(None));
        assert_eq!(parse_price("-1", "GBP"), None);
        assert_eq!(parse_price("1.234", "GBP"), None);
        assert_eq!(parse_price("1.1", "JPY"), None);
    }

    #[test]
    fn prices_use_the_currency_symbol_for_display() {
        assert_eq!(format_price(4_800, "GBP"), "£48.00");
        assert_eq!(format_price(4_800, "USD"), "$48.00");
        assert_eq!(format_price(100, "JPY"), "¥100");
    }

    #[test]
    fn image_validation_accepts_supported_formats_and_rejects_invalid_data() {
        use base64::Engine;
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC")
            .unwrap();
        assert_eq!(validate_image(&png), Some("png"));
        assert_eq!(validate_image(b"not an image"), None);
    }

    #[tokio::test]
    async fn claims_are_private_to_owners_and_quantity_is_transactional() {
        let Ok(database_url) = std::env::var("DATABASE_URL") else {
            return;
        };
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(&database_url)
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let user_id = Uuid::new_v4();
        let mut user_handle = [0u8; 32];
        OsRng.fill_bytes(&mut user_handle);
        sqlx::query("INSERT INTO users (id, webauthn_user_handle, account_name, display_name) VALUES ($1, $2, $3, 'Privacy Regression')")
            .bind(user_id).bind(user_handle.as_slice()).bind(format!("privacy-{}", &user_id.simple().to_string()[..8]))
            .execute(&pool).await.unwrap();
        let mut public_id = [0u8; 32];
        OsRng.fill_bytes(&mut public_id);
        let wishlist_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO wishlists (owner_id, public_id, title) VALUES ($1, $2, 'Privacy test') RETURNING id",
        ).bind(user_id).bind(public_id.as_slice()).fetch_one(&pool).await.unwrap();
        let item_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO wishlist_items (wishlist_id, name, max_quantity) VALUES ($1, 'One of a kind', 1) RETURNING id",
        ).bind(wishlist_id).fetch_one(&pool).await.unwrap();
        let session_token = format!("owner-{}", user_id.simple());
        let session_hash = Sha256::digest(session_token.as_bytes()).to_vec();
        let csrf = [7u8; 32];
        sqlx::query("INSERT INTO sessions (user_id, token_hash, csrf_secret, expires_at) VALUES ($1, $2, $3, now() + interval '1 hour')")
            .bind(user_id).bind(session_hash).bind(csrf.as_slice()).execute(&pool).await.unwrap();
        let origin = url::Url::parse("http://localhost:3000").unwrap();
        let webauthn = webauthn_rs::prelude::WebauthnBuilder::new("localhost", &origin)
            .unwrap()
            .rp_name("Wishlist")
            .build()
            .unwrap();
        let image_storage_path =
            std::env::temp_dir().join(format!("wishlist-test-images-{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&image_storage_path)
            .await
            .unwrap();
        let app = router(pool.clone(), webauthn, image_storage_path);
        let owner_uri = Request::builder()
            .uri("/account/wishlists")
            .header("cookie", format!("__Host-wishlist_session={session_token}"))
            .body(Body::empty())
            .unwrap();
        let owner_response = app.clone().oneshot(owner_uri).await.unwrap();
        assert_eq!(owner_response.status(), StatusCode::OK);
        let before = http_body_util::BodyExt::collect(owner_response.into_body())
            .await
            .unwrap()
            .to_bytes();
        let invalid_csrf = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/wishlists")
                    .header("cookie", format!("__Host-wishlist_session={session_token}"))
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("title=forged&description=&csrf=bad"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(invalid_csrf.status(), StatusCode::FORBIDDEN);

        let public_id = URL_SAFE_NO_PAD.encode(public_id);
        let owner_public = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/w/{public_id}"))
                    .header("cookie", format!("__Host-wishlist_session={session_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let owner_public_before = http_body_util::BodyExt::collect(owner_public.into_body())
            .await
            .unwrap()
            .to_bytes();
        let claim_request = || {
            Request::builder()
                .method("POST")
                .uri(format!("/w/{public_id}/claim"))
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(format!("item_id={item_id}&quantity=1")))
                .unwrap()
        };
        let (a, b) = tokio::join!(
            app.clone().oneshot(claim_request()),
            app.clone().oneshot(claim_request()),
        );
        let a = a.unwrap();
        let b = b.unwrap();
        let statuses = [a.status(), b.status()];
        assert!(statuses.contains(&StatusCode::SEE_OTHER));
        assert!(statuses.contains(&StatusCode::CONFLICT));
        let successful_claim = if a.status() == StatusCode::SEE_OTHER {
            a
        } else {
            b
        };
        let location = successful_claim
            .headers()
            .get(axum::http::header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        assert_eq!(location, format!("/w/{public_id}?claimed=1"));
        let vault_cookie = successful_claim
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        assert!(vault_cookie.contains("HttpOnly"));
        assert!(vault_cookie.contains("SameSite=Lax"));
        assert!(vault_cookie.contains("Secure"));
        let cookie_pair = vault_cookie.split(';').next().unwrap().to_owned();
        let raw_token = cookie_pair.split('=').nth(1).unwrap();
        let raw_token = URL_SAFE_NO_PAD.decode(raw_token).unwrap();
        let vault_hash: Vec<u8> = sqlx::query_scalar(
            "SELECT v.token_hash FROM claim_vaults v JOIN claims c ON c.vault_id=v.id WHERE c.item_id=$1",
        )
                .bind(item_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(vault_hash, Sha256::digest(&raw_token).to_vec());
        let claim_token_hash: Vec<u8> =
            sqlx::query_scalar("SELECT token_hash FROM claims WHERE item_id = $1")
                .bind(item_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_ne!(
            claim_token_hash, raw_token,
            "the vault cookie credential is separate from the claim management secret"
        );
        let inline_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/w/{public_id}"))
                    .header("cookie", cookie_pair.clone())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(inline_response.status(), StatusCode::OK);
        let manage_body = http_body_util::BodyExt::collect(inline_response.into_body())
            .await
            .unwrap()
            .to_bytes();
        assert!(
            String::from_utf8(manage_body.to_vec())
                .unwrap()
                .contains("Manage your claims")
        );
        let no_cookie_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/w/{public_id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let no_cookie_body = http_body_util::BodyExt::collect(no_cookie_response.into_body())
            .await
            .unwrap()
            .to_bytes();
        assert!(
            !String::from_utf8(no_cookie_body.to_vec())
                .unwrap()
                .contains("Manage your claims")
        );
        let unrelated_id = {
            let mut bytes = [0u8; 32];
            OsRng.fill_bytes(&mut bytes);
            URL_SAFE_NO_PAD.encode(bytes)
        };
        let unrelated_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/w/{unrelated_id}"))
                    .header("cookie", cookie_pair.clone())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let unrelated_body = http_body_util::BodyExt::collect(unrelated_response.into_body())
            .await
            .unwrap()
            .to_bytes();
        assert!(
            !String::from_utf8(unrelated_body.to_vec())
                .unwrap()
                .contains("Manage your claims")
        );
        let claims: i64 =
            sqlx::query_scalar("SELECT COALESCE(SUM(quantity), 0) FROM claims WHERE item_id = $1")
                .bind(item_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            claims, 1,
            "concurrent claims must not exceed the item quantity"
        );

        let owner_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/account/wishlists")
                    .header("cookie", format!("__Host-wishlist_session={session_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let after = http_body_util::BodyExt::collect(owner_response.into_body())
            .await
            .unwrap()
            .to_bytes();
        assert_eq!(
            before, after,
            "owner-accessible wishlist response must not reveal claim state"
        );
        let owner_public = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/w/{public_id}"))
                    .header("cookie", format!("__Host-wishlist_session={session_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let owner_public_after = http_body_util::BodyExt::collect(owner_public.into_body())
            .await
            .unwrap()
            .to_bytes();
        assert_eq!(
            owner_public_before, owner_public_after,
            "owner rendering of public URL must not expose claimed quantities"
        );
        sqlx::query("UPDATE wishlist_items SET renewal_months = 6 WHERE id = $1")
            .bind(item_id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE claims SET created_at = now() - interval '7 months' WHERE item_id = $1",
        )
        .bind(item_id)
        .execute(&pool)
        .await
        .unwrap();
        let renewed_claim = app.clone().oneshot(claim_request()).await.unwrap();
        assert_eq!(
            renewed_claim.status(),
            StatusCode::SEE_OTHER,
            "an aged-out claim must stop counting toward recurring availability"
        );

        let private_public_id = {
            let mut bytes = [0u8; 32];
            OsRng.fill_bytes(&mut bytes);
            bytes
        };
        let salt = SaltString::generate(&mut PasswordOsRng);
        let password_hash = Argon2::default()
            .hash_password(b"correct horse battery staple", &salt)
            .unwrap()
            .to_string();
        let private_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO wishlists (owner_id, public_id, title, access_mode, password_hash) VALUES ($1, $2, 'Private test', 'password', $3) RETURNING id",
        ).bind(user_id).bind(private_public_id.as_slice()).bind(password_hash).fetch_one(&pool).await.unwrap();
        let private_item_id = sqlx::query_scalar::<_, Uuid>("INSERT INTO wishlist_items (wishlist_id, name) VALUES ($1, 'Secret item') RETURNING id")
            .bind(private_id).fetch_one(&pool).await.unwrap();
        let private_url = format!("/w/{}", URL_SAFE_NO_PAD.encode(private_public_id));
        let denied = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&private_url)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(denied.status(), StatusCode::OK);
        let denied_body = http_body_util::BodyExt::collect(denied.into_body())
            .await
            .unwrap()
            .to_bytes();
        assert!(
            String::from_utf8(denied_body.to_vec())
                .unwrap()
                .contains("Private test is protected")
        );
        let granted = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("{private_url}/password"))
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("password=correct+horse+battery+staple"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(granted.status(), StatusCode::SEE_OTHER);
        let access_cookie = granted
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        assert!(
            !granted.headers()[axum::http::header::SET_COOKIE]
                .to_str()
                .unwrap()
                .contains("Max-Age"),
            "password access should last only for the browser session"
        );
        let unlocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(&private_url)
                    .header("cookie", access_cookie.clone())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let unlocked_body = http_body_util::BodyExt::collect(unlocked.into_body())
            .await
            .unwrap()
            .to_bytes();
        assert!(
            String::from_utf8(unlocked_body.to_vec())
                .unwrap()
                .contains("Secret item")
        );
        let protected_claim = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("{private_url}/claim"))
                    .header("cookie", access_cookie)
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(format!("item_id={private_item_id}&quantity=1")))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(protected_claim.status(), StatusCode::SEE_OTHER);

        let vault_claim_id: Uuid = sqlx::query_scalar("SELECT id FROM claims WHERE item_id = $1")
            .bind(item_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        let rejected_release = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/w/{public_id}/claims/{vault_claim_id}/release"))
                    .header("cookie", cookie_pair.clone())
                    .header("origin", "https://attacker.example")
                    .header("host", "localhost:3000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rejected_release.status(), StatusCode::FORBIDDEN);
        let release_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/w/{public_id}/claims/{vault_claim_id}/release"))
                    .header("cookie", cookie_pair)
                    .header("origin", "http://localhost:3000")
                    .header("host", "localhost:3000")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(release_response.status(), StatusCode::SEE_OTHER);
        let released_count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM claims WHERE item_id = $1")
                .bind(item_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(
            released_count, 1,
            "releasing the original aged-out claim must not delete the newer claim"
        );

        let reopened_token = URL_SAFE_NO_PAD.encode([9u8; 32]);
        sqlx::query("INSERT INTO claims (item_id, quantity, token_hash) VALUES ($1, 1, $2)")
            .bind(item_id)
            .bind(Sha256::digest([9u8; 32]).to_vec())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO claims (item_id, quantity, token_hash, created_at) VALUES ($1, 1, $2, now() - interval '7 months')",
        )
        .bind(item_id)
        .bind(Sha256::digest([8u8; 32]).to_vec())
        .execute(&pool)
        .await
        .unwrap();
        let reopen_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/wishlists/{wishlist_id}/items/{item_id}/reopen"))
                    .header("cookie", format!("__Host-wishlist_session={session_token}"))
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(format!(
                        "csrf={}&confirmation=yes",
                        URL_SAFE_NO_PAD.encode(csrf)
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reopen_response.status(), StatusCode::SEE_OTHER);
        let inactive = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/claims/manage/{reopened_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(inactive.status(), StatusCode::OK);
        let inactive_body = http_body_util::BodyExt::collect(inactive.into_body())
            .await
            .unwrap()
            .to_bytes();
        let inactive_html = String::from_utf8(inactive_body.to_vec()).unwrap();
        assert!(inactive_html.contains("This claim is no longer active"));
        assert!(inactive_html.contains(&format!("/w/{public_id}")));
        let active_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM claims WHERE item_id = $1 AND created_at >= now() - interval '6 months'",
        )
        .bind(item_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(active_count, 0, "reopen cancels current claims");
        let historical_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM claims WHERE item_id = $1 AND created_at < now() - interval '6 months'",
        )
        .bind(item_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(historical_count, 1, "aged-out claims remain manageable");

        let recovery_code = "test-single-use-recovery";
        sqlx::query("INSERT INTO recovery_codes (user_id, code_hash) VALUES ($1, $2)")
            .bind(user_id)
            .bind(Sha256::digest(recovery_code.as_bytes()).to_vec())
            .execute(&pool)
            .await
            .unwrap();
        let recovery_request = || {
            Request::builder()
                .method("POST")
                .uri("/account/recovery")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(format!(
                    "account_name=privacy-{}&code={recovery_code}",
                    &user_id.simple().to_string()[..8]
                )))
                .unwrap()
        };
        let recovered = app.clone().oneshot(recovery_request()).await.unwrap();
        assert_eq!(recovered.status(), StatusCode::SEE_OTHER);
        let replay = app.clone().oneshot(recovery_request()).await.unwrap();
        assert_eq!(
            replay.status(),
            StatusCode::UNAUTHORIZED,
            "recovery codes must be single-use"
        );

        let registration_invite = {
            let mut token = [0u8; 32];
            OsRng.fill_bytes(&mut token);
            token
        };
        sqlx::query("INSERT INTO registration_invites (token_hash, expires_at) VALUES ($1, now() + interval '7 days')")
            .bind(Sha256::digest(registration_invite).to_vec())
            .execute(&pool)
            .await
            .unwrap();
        let started = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/register/start")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "display_name": "WebAuthn Test",
                            "invite_token": URL_SAFE_NO_PAD.encode(registration_invite)
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(started.status(), StatusCode::OK);
        let pending = started
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .split('=')
            .nth(1)
            .unwrap()
            .to_owned();
        let registration_options = http_body_util::BodyExt::collect(started.into_body())
            .await
            .unwrap()
            .to_bytes();
        let registration_options: Value = serde_json::from_slice(&registration_options).unwrap();
        assert_eq!(
            registration_options
                .pointer("/publicKey/authenticatorSelection/residentKey")
                .and_then(Value::as_str),
            Some("required"),
            "new passkeys must be discoverable for username-less sign-in"
        );
        assert_eq!(
            registration_options
                .pointer("/publicKey/authenticatorSelection/requireResidentKey")
                .and_then(Value::as_bool),
            Some(true)
        );
        let (_, challenge_id) = pending.split_once('.').unwrap();
        let challenge_state: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT state_data FROM webauthn_challenges WHERE id = $1")
                .bind(Uuid::parse_str(challenge_id).unwrap())
                .fetch_optional(&pool)
                .await
                .unwrap();
        assert!(
            challenge_state.is_some_and(|state| !state.is_empty()),
            "the full WebAuthn ceremony state must be persisted server-side"
        );
        let login_started = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/auth/login/start")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login_started.status(), StatusCode::OK);
        let login_pending = login_started
            .headers()
            .get(axum::http::header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_owned();
        let discoverable_challenge = login_pending
            .strip_prefix("discoverable.")
            .and_then(|id| Uuid::parse_str(id).ok())
            .expect("username-less login should bind to a server-side challenge");
        let anonymous_challenge: Option<Option<Uuid>> =
            sqlx::query_scalar("SELECT user_id FROM webauthn_challenges WHERE id = $1")
                .bind(discoverable_challenge)
                .fetch_optional(&pool)
                .await
                .unwrap();
        assert_eq!(
            anonymous_challenge,
            Some(None),
            "username-less auth challenge must not be bound to a guessed account"
        );

        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user_id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM users WHERE account_name = $1")
            .bind(format!(
                "account-{}",
                Uuid::parse_str(
                    pending
                        .split_once('.')
                        .expect("pending registration has account ID")
                        .0
                )
                .unwrap()
                .simple()
            ))
            .execute(&pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn registration_invites_reject_expired_and_consumed_tokens() {
        let Ok(database_url) = std::env::var("DATABASE_URL") else {
            return;
        };
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect(&database_url)
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();

        let valid_secret = {
            let mut secret = [0u8; 32];
            OsRng.fill_bytes(&mut secret);
            secret
        };
        let valid_hash = Sha256::digest(valid_secret).to_vec();
        sqlx::query("INSERT INTO registration_invites (token_hash, expires_at) VALUES ($1, now() + interval '7 days')")
            .bind(&valid_hash)
            .execute(&pool)
            .await
            .unwrap();
        let valid_token = URL_SAFE_NO_PAD.encode(valid_secret);
        assert!(invite_is_valid(&pool, &valid_token).await);

        let consumed = sqlx::query("UPDATE registration_invites SET used_at=now() WHERE token_hash=$1 AND used_at IS NULL AND expires_at > now()")
            .bind(&valid_hash)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(consumed.rows_affected(), 1);
        assert!(!invite_is_valid(&pool, &valid_token).await);

        let expired_secret = {
            let mut secret = [0u8; 32];
            OsRng.fill_bytes(&mut secret);
            secret
        };
        let expired_hash = Sha256::digest(expired_secret).to_vec();
        sqlx::query("INSERT INTO registration_invites (token_hash, created_at, expires_at) VALUES ($1, now() - interval '2 days', now() - interval '1 day')")
            .bind(&expired_hash)
            .execute(&pool)
            .await
            .unwrap();
        assert!(!invite_is_valid(&pool, &URL_SAFE_NO_PAD.encode(expired_secret)).await);

        sqlx::query("DELETE FROM registration_invites WHERE token_hash IN ($1, $2)")
            .bind(valid_hash)
            .bind(expired_hash)
            .execute(&pool)
            .await
            .unwrap();
    }
}
