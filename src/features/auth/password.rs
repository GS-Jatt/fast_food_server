use std::sync::LazyLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

use crate::shared::error::{AppError, AppResult};

/// Hashed once and checked against when a login names an unknown email, so
/// that response time does not reveal which emails have accounts.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| hash_blocking("dummy password").unwrap());

/// Argon2id PHC string with a random salt. Runs off the async runtime because
/// hashing is deliberately slow.
pub async fn hash(plain: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || hash_blocking(&plain))
        .await
        .map_err(|err| AppError::Internal(format!("hash task failed: {err}")))?
}

/// Checks `plain` against `stored`; with `stored = None` it still does the
/// work of a check and returns false.
pub async fn verify(plain: String, stored: Option<String>) -> bool {
    tokio::task::spawn_blocking(move || {
        let hash = stored.as_deref().unwrap_or(DUMMY_HASH.as_str());
        let matches = PasswordHash::new(hash).is_ok_and(|parsed| {
            Argon2::default()
                .verify_password(plain.as_bytes(), &parsed)
                .is_ok()
        });
        matches && stored.is_some()
    })
    .await
    .unwrap_or(false)
}

fn hash_blocking(plain: &str) -> AppResult<String> {
    Argon2::default()
        .hash_password(plain.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|err| AppError::Internal(format!("password hashing failed: {err}")))
}
