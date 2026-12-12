use sqlx::{PgConnection, PgExecutor, PgPool, types::Json};
use uuid::Uuid;

use super::model::{CartEntry, CartLine};

/// The caller's cart lines priced from live menu rows, in the order they were
/// added. Archived items are left out.
pub async fn load_lines(db: impl PgExecutor<'_>, user_id: Uuid) -> sqlx::Result<Vec<CartLine>> {
    sqlx::query_as(
        "SELECT m.id AS menu_item_id, m.name, m.image_url,
                m.price_paise AS unit_price_paise,
                (e.item ->> 'quantity')::int AS quantity, m.sold_out
         FROM carts c
         CROSS JOIN LATERAL jsonb_array_elements(c.items) WITH ORDINALITY AS e (item, position)
         JOIN menu_items m
           ON m.id = (e.item ->> 'menuItemId')::int AND m.archived_at IS NULL
         WHERE c.user_id = $1
         ORDER BY e.position",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// Which of `ids` are live (not archived) menu items.
pub async fn live_item_ids(db: &PgPool, ids: &[i32]) -> sqlx::Result<Vec<i32>> {
    sqlx::query_scalar("SELECT id FROM menu_items WHERE id = ANY($1) AND archived_at IS NULL")
        .bind(ids)
        .fetch_all(db)
        .await
}

pub async fn save(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    entries: &[CartEntry],
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO carts (user_id, items) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE SET items = EXCLUDED.items, updated_at = now()",
    )
    .bind(user_id)
    .bind(Json(entries))
    .execute(db)
    .await?;
    Ok(())
}

/// Locks the caller's cart row until the transaction ends, so two checkouts
/// or reorders of the same cart run one after the other. Creates an empty row
/// first: without one there is nothing to lock and both would write.
pub async fn lock(db: &mut PgConnection, user_id: Uuid) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO carts (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING")
        .bind(user_id)
        .execute(&mut *db)
        .await?;
    sqlx::query("SELECT 1 FROM carts WHERE user_id = $1 FOR UPDATE")
        .bind(user_id)
        .fetch_one(db)
        .await?;
    Ok(())
}
