use sqlx::PgPool;
use uuid::Uuid;

use super::model::{Role, UserDto};

const USER_COLUMNS: &str = "id, name, email::text AS email, role, is_demo";

/// Stored in place of a hash for demo users: not a PHC string, so no password
/// ever verifies against it.
const NO_PASSWORD: &str = "!demo";

pub async fn insert_user(
    db: &PgPool,
    name: &str,
    email: &str,
    password_hash: &str,
) -> sqlx::Result<UserDto> {
    sqlx::query_as(&format!(
        "INSERT INTO users (name, email, password_hash) VALUES ($1, $2, $3)
         RETURNING {USER_COLUMNS}"
    ))
    .bind(name)
    .bind(email)
    .bind(password_hash)
    .fetch_one(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Credentials {
    #[sqlx(flatten)]
    pub user: UserDto,
    pub password_hash: String,
}

pub async fn find_credentials(db: &PgPool, email: &str) -> sqlx::Result<Option<Credentials>> {
    sqlx::query_as(&format!(
        "SELECT {USER_COLUMNS}, password_hash FROM users WHERE email = $1::citext"
    ))
    .bind(email)
    .fetch_optional(db)
    .await
}

pub async fn find_user(db: &PgPool, id: Uuid) -> sqlx::Result<Option<UserDto>> {
    sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users WHERE id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// A temporary account for the demo buttons, with no usable password.
pub async fn insert_demo_user(db: &PgPool, role: Role) -> sqlx::Result<UserDto> {
    let (name, role_name) = match role {
        Role::Customer => ("Demo guest", "customer"),
        Role::Staff => ("Demo kitchen", "staff"),
    };
    sqlx::query_as(&format!(
        "INSERT INTO users (name, email, password_hash, role, is_demo)
         VALUES ($1, $2, $3, $4, true)
         RETURNING {USER_COLUMNS}"
    ))
    .bind(name)
    .bind(format!("demo-{}@demo.invalid", Uuid::new_v4()))
    .bind(NO_PASSWORD)
    .bind(role_name)
    .fetch_one(db)
    .await
}

/// Demo accounts created in the last hour.
pub async fn count_recent_demo_users(db: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM users WHERE is_demo AND created_at > now() - interval '1 hour'",
    )
    .fetch_one(db)
    .await
}

/// Deletes demo accounts older than a day, with their carts, orders and
/// favourites (all cascade). Returns how many accounts went.
pub async fn purge_demo_users(db: &PgPool) -> sqlx::Result<u64> {
    let result =
        sqlx::query("DELETE FROM users WHERE is_demo AND created_at < now() - interval '1 day'")
            .execute(db)
            .await?;
    Ok(result.rows_affected())
}
