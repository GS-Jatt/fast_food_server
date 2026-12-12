use sqlx::PgPool;
use uuid::Uuid;

use super::model::UserDto;

const USER_COLUMNS: &str = "id, name, email::text AS email, role";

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
