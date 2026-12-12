use std::sync::LazyLock;

use tokio::sync::Semaphore;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

use crate::shared::error::{AppError, AppResult};

/// Each argon2id run holds ~19 MiB; this caps memory under a login flood.
const MAX_CONCURRENT_HASHES: usize = 4;
static HASH_PERMITS: Semaphore = Semaphore::const_new(MAX_CONCURRENT_HASHES);

/// Hashed once and checked against when a login names an unknown email, so
/// that response time does not reveal which emails have accounts.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| hash_blocking("dummy password").unwrap());

/// Argon2id PHC string with a random salt. Runs off the async runtime because
/// hashing is deliberately slow.
pub async fn hash(plain: String) -> AppResult<String> {
    run_limited(move || hash_blocking(&plain)).await?
}

/// Checks `plain` against `stored`; with `stored = None` it still does the
/// work of a check and returns false.
pub async fn verify(plain: String, stored: Option<String>) -> bool {
    run_limited(move || {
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

/// Runs an argon2 job on the blocking pool, at most `MAX_CONCURRENT_HASHES`
/// at a time; extra requests wait for a permit.
async fn run_limited<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> AppResult<T> {
    let _permit = HASH_PERMITS
        .acquire()
        .await
        .map_err(|_| AppError::Internal("hash limiter closed".to_owned()))?;
    tokio::task::spawn_blocking(move || {
        #[cfg(test)]
        let _tracked = test_tracking::enter();
        job()
    })
    .await
    .map_err(|err| AppError::Internal(format!("hash task failed: {err}")))
}

fn hash_blocking(plain: &str) -> AppResult<String> {
    Argon2::default()
        .hash_password(plain.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|err| AppError::Internal(format!("password hashing failed: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_hashing_is_bounded() {
        let jobs: Vec<_> = (0..12)
            .map(|_| tokio::spawn(hash("password123".to_owned())))
            .collect();
        for job in jobs {
            job.await.unwrap().unwrap();
        }
        let peak = test_tracking::PEAK.load(std::sync::atomic::Ordering::SeqCst);
        assert!(peak <= MAX_CONCURRENT_HASHES, "{peak} hashes ran at once");
    }
}

/// Counts argon2 runs in flight so the test can see the peak.
#[cfg(test)]
mod test_tracking {
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
    pub static PEAK: AtomicUsize = AtomicUsize::new(0);

    pub struct Guard;

    pub fn enter() -> Guard {
        let now = IN_FLIGHT.fetch_add(1, Ordering::SeqCst) + 1;
        PEAK.fetch_max(now, Ordering::SeqCst);
        Guard
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
        }
    }
}
