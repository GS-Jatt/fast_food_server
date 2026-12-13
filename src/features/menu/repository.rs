use sqlx::PgPool;

use super::model::{CategoryDto, MenuItemDto, MenuItemFields, NewMenuItem};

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

pub async fn insert_item(db: &PgPool, item: &NewMenuItem) -> sqlx::Result<MenuItemDto> {
    sqlx::query_as(&format!(
        "INSERT INTO menu_items AS m
             (category_id, name, description, price_paise, image_url, ingredients, is_veg, sold_out)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING {MENU_ITEM_COLUMNS}"
    ))
    .bind(item.category_id)
    .bind(&item.name)
    .bind(&item.description)
    .bind(item.price_paise)
    .bind(&item.image_url)
    .bind(&item.ingredients)
    .bind(item.is_veg)
    .bind(item.sold_out)
    .fetch_one(db)
    .await
}

/// Applies the present fields to a live item. `RowNotFound` when the item is
/// missing or archived.
pub async fn update_item(
    db: &PgPool,
    id: i32,
    fields: &MenuItemFields,
) -> sqlx::Result<MenuItemDto> {
    sqlx::query_as(&format!(
        "UPDATE menu_items AS m SET
             category_id = COALESCE($2, m.category_id),
             name        = COALESCE($3, m.name),
             description = COALESCE($4, m.description),
             price_paise = COALESCE($5, m.price_paise),
             image_url   = COALESCE($6, m.image_url),
             ingredients = COALESCE($7, m.ingredients),
             is_veg      = COALESCE($8, m.is_veg),
             sold_out    = COALESCE($9, m.sold_out)
         WHERE m.id = $1 AND m.archived_at IS NULL
         RETURNING {MENU_ITEM_COLUMNS}"
    ))
    .bind(id)
    .bind(fields.category_id)
    .bind(&fields.name)
    .bind(&fields.description)
    .bind(fields.price_paise)
    .bind(&fields.image_url)
    .bind(&fields.ingredients)
    .bind(fields.is_veg)
    .bind(fields.sold_out)
    .fetch_one(db)
    .await
}

/// Archives a live item; `false` when it was missing or already archived.
pub async fn archive_item(db: &PgPool, id: i32) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE menu_items SET archived_at = now() WHERE id = $1 AND archived_at IS NULL",
    )
    .bind(id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Puts the menu back as shipped: dishes staff added are archived, and every
/// seed dish gets its seed values back, unarchived. Changed seed dishes are
/// archived first, because the live-name index is checked row by row and two
/// renamed dishes could otherwise collide halfway through the restore.
/// Returns how many dishes changed.
pub async fn restore_seed_menu(db: &PgPool) -> sqlx::Result<u64> {
    let mut tx = db.begin().await?;
    // Staff writes wait until the reset commits. Otherwise a dish inserted
    // mid-reset is missed by the archive step, and when it is named like a
    // seed dish, unarchiving that seed dish breaks the live-name index and
    // the whole reset rolls back.
    sqlx::query("LOCK TABLE menu_items IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    let added = sqlx::query(
        "UPDATE menu_items SET archived_at = now()
         WHERE archived_at IS NULL
           AND id NOT IN (SELECT menu_item_id FROM menu_item_seeds)",
    )
    .execute(&mut *tx)
    .await?;
    let changed: Vec<i32> = sqlx::query_scalar(
        "UPDATE menu_items m SET archived_at = COALESCE(m.archived_at, now())
         FROM menu_item_seeds s
         WHERE m.id = s.menu_item_id
           AND (m.archived_at IS NOT NULL
                OR (m.category_id, m.name, m.description, m.price_paise, m.image_url,
                    m.ingredients, m.is_veg, m.sold_out)
                   IS DISTINCT FROM
                   (s.category_id, s.name, s.description, s.price_paise, s.image_url,
                    s.ingredients, s.is_veg, s.sold_out))
         RETURNING m.id",
    )
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE menu_items m SET
             category_id = s.category_id, name = s.name, description = s.description,
             price_paise = s.price_paise, image_url = s.image_url,
             ingredients = s.ingredients, is_veg = s.is_veg, sold_out = s.sold_out,
             archived_at = NULL
         FROM menu_item_seeds s
         WHERE m.id = s.menu_item_id AND m.id = ANY($1)",
    )
    .bind(&changed)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(added.rows_affected() + changed.len() as u64)
}

/// Makes `%`, `_` and `\` in user search text match literally.
fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
