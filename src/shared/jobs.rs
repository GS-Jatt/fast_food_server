//! Housekeeping that keeps the public demo tidy, run inside the API process:
//! expired demo users are purged and the seed menu is restored, hourly.
//! Single instance only: two API instances would each run every job.

use std::time::Duration;

use sqlx::PgPool;

use crate::features::{auth, menu};

const HOURLY: Duration = Duration::from_secs(60 * 60);

/// Starts the background jobs. Each one logs its failures and tries again on
/// the next tick; none can stop the server.
pub fn spawn(db: PgPool) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(HOURLY);
        loop {
            tick.tick().await;
            match auth::repository::purge_demo_users(&db).await {
                Ok(0) => {}
                Ok(removed) => tracing::info!(removed, "purged expired demo users"),
                Err(err) => tracing::error!(%err, "demo user purge failed"),
            }
            match menu::repository::restore_seed_menu(&db).await {
                Ok(0) => {}
                Ok(changed) => tracing::info!(changed, "restored the seed menu"),
                Err(err) => tracing::error!(%err, "seed menu restore failed"),
            }
        }
    });
}
