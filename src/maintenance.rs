use sqlx::PgPool;
use std::time::Duration;

const PURGE_INTERVAL: Duration = Duration::from_secs(3600);

/// Removes rows that can never be used again. Long-running servers would
/// otherwise accumulate them until the next restart.
pub async fn purge_expired(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM sessions WHERE expires_at <= now() OR last_seen_at <= now() - interval '14 days'",
    )
        .execute(pool)
        .await?;
    sqlx::query(
        "DELETE FROM webauthn_challenges WHERE expires_at <= now() OR consumed_at IS NOT NULL",
    )
    .execute(pool)
    .await?;
    sqlx::query("DELETE FROM wishlist_access_sessions WHERE expires_at <= now()")
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM registration_invites WHERE expires_at <= now() - interval '30 days'")
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM revoked_claim_links WHERE revoked_at <= now() - interval '1 year'")
        .execute(pool)
        .await?;
    release_abandoned_registrations(pool).await
}

/// A registration that never finished its passkey ceremony leaves a user with
/// no passkeys and a spent invite. Remove the user and hand the invite back.
async fn release_abandoned_registrations(pool: &PgPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        r#"UPDATE registration_invites SET used_at = NULL, used_by = NULL
           WHERE used_by IN (
               SELECT u.id FROM users u
               WHERE u.created_at < now() - interval '1 hour'
                 AND NOT EXISTS (SELECT 1 FROM passkeys p WHERE p.user_id = u.id)
                 AND NOT EXISTS (SELECT 1 FROM wishlists w WHERE w.owner_id = u.id)
                 AND NOT EXISTS (SELECT 1 FROM sessions s WHERE s.user_id = u.id))
             AND expires_at > now()"#,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        r#"DELETE FROM users u
           WHERE u.created_at < now() - interval '1 hour'
             AND NOT EXISTS (SELECT 1 FROM passkeys p WHERE p.user_id = u.id)
             AND NOT EXISTS (SELECT 1 FROM wishlists w WHERE w.owner_id = u.id)
             AND NOT EXISTS (SELECT 1 FROM sessions s WHERE s.user_id = u.id)"#,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub fn spawn_purge_task(pool: PgPool) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(PURGE_INTERVAL);
        loop {
            interval.tick().await;
            if let Err(error) = purge_expired(&pool).await {
                tracing::error!(?error, "periodic purge failed");
            }
        }
    });
}
