use sqlx::PgPool;
use uuid::Uuid;

use crate::features::menu::{model::MenuItemDto, repository::MENU_ITEM_COLUMNS};

/// The user's saved dishes that are still on the menu, newest first.
pub async fn list(db: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<MenuItemDto>> {
    sqlx::query_as(&format!(
        "SELECT {MENU_ITEM_COLUMNS}
         FROM favorites f
         JOIN menu_items m ON m.id = f.menu_item_id AND m.archived_at IS NULL
         WHERE f.user_id = $1
         ORDER BY f.created_at DESC, m.id"
    ))
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// Saves a live dish. False when no live dish has that id; true when it is
/// saved, including when it already was.
pub async fn add(db: &PgPool, user_id: Uuid, menu_item_id: i32) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "WITH item AS (
             SELECT id FROM menu_items WHERE id = $2 AND archived_at IS NULL
         ), saved AS (
             INSERT INTO favorites (user_id, menu_item_id)
             SELECT $1, id FROM item
             ON CONFLICT DO NOTHING
         )
         SELECT EXISTS (SELECT 1 FROM item)",
    )
    .bind(user_id)
    .bind(menu_item_id)
    .fetch_one(db)
    .await
}

pub async fn remove(db: &PgPool, user_id: Uuid, menu_item_id: i32) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM favorites WHERE user_id = $1 AND menu_item_id = $2")
        .bind(user_id)
        .bind(menu_item_id)
        .execute(db)
        .await?;
    Ok(())
}
