use std::sync::Arc;

use sqlx::PgPool;

use super::events::EventBus;
use crate::features::auth::token::JwtKeys;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub jwt: Arc<JwtKeys>,
    pub events: EventBus,
}
