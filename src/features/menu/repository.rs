use sqlx::PgPool;

use super::model::{CategoryDto, MenuItemDto};

pub(crate) const MENU_ITEM_COLUMNS: &str = "m.id, m.category_id, m.name, m.description, m.price_paise, \
     m.image_url, m.ingredients, m.is_veg, m.sold_out";

pub async fn list_categories(db: &PgPool) -> sqlx::Result<Vec<CategoryDto>> {
    sqlx::query_as("SELECT id, name, sort_order FROM categories ORDER BY sort_order")
        .fetch_all(db)
        .await
}

/// Live (non-archived) items, optionally filtered by category and by a
/// case-insensitive search over the name and ingredients.
pub async fn list_items(
    db: &PgPool,
    category_id: Option<i32>,
    search: Option<&str>,
) -> sqlx::Result<Vec<MenuItemDto>> {
    let pattern = search.map(|text| format!("%{}%", escape_like(text)));
    sqlx::query_as(&format!(
        "SELECT {MENU_ITEM_COLUMNS}
         FROM menu_items m
         JOIN categories c ON c.id = m.category_id
         WHERE m.archived_at IS NULL
           AND ($1::int IS NULL OR m.category_id = $1)
           AND ($2::text IS NULL
                OR m.name ILIKE $2
                OR EXISTS (SELECT 1 FROM unnest(m.ingredients) AS i WHERE i ILIKE $2))
         ORDER BY c.sort_order, m.name"
    ))
    .bind(category_id)
    .bind(pattern)
    .fetch_all(db)
    .await
}

pub async fn find_item(db: &PgPool, id: i32) -> sqlx::Result<MenuItemDto> {
    sqlx::query_as(&format!(
        "SELECT {MENU_ITEM_COLUMNS} FROM menu_items m WHERE m.id = $1 AND m.archived_at IS NULL"
    ))
    .bind(id)
    .fetch_one(db)
    .await
}

/// Makes `%`, `_` and `\` in user search text match literally.
fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
