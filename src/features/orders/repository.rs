use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::model::{DeliveryDetails, OrderDto, OrderItemDto, OrderSummaryDto, ReorderLine};
use crate::features::cart::model::CartLine;

/// Newest orders shown in a customer's history.
const ORDER_HISTORY_LIMIT: i64 = 50;

pub async fn insert_order(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    delivery: &DeliveryDetails,
    total_paise: i32,
) -> sqlx::Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO orders (user_id, total_paise, delivery_name, phone, address, note)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(user_id)
    .bind(total_paise)
    .bind(&delivery.name)
    .bind(&delivery.phone)
    .bind(&delivery.address)
    .bind(&delivery.note)
    .fetch_one(db)
    .await
}

/// Copies each line's name and current price into the order, numbered in bill
/// order, in one round trip.
pub async fn insert_items(
    db: impl PgExecutor<'_>,
    order_id: Uuid,
    lines: &[CartLine],
) -> sqlx::Result<()> {
    let ids: Vec<i32> = lines.iter().map(|l| l.menu_item_id).collect();
    let names: Vec<&str> = lines.iter().map(|l| l.name.as_str()).collect();
    let prices: Vec<i32> = lines.iter().map(|l| l.unit_price_paise).collect();
    let quantities: Vec<i32> = lines.iter().map(|l| l.quantity).collect();
    sqlx::query(
        "INSERT INTO order_items (order_id, menu_item_id, name, unit_price_paise, quantity, line_number)
         SELECT $1, line.menu_item_id, line.name, line.unit_price_paise, line.quantity, line.line_number
         FROM unnest($2::int[], $3::text[], $4::int[], $5::int[])
              WITH ORDINALITY AS line (menu_item_id, name, unit_price_paise, quantity, line_number)",
    )
    .bind(order_id)
    .bind(ids)
    .bind(names)
    .bind(prices)
    .bind(quantities)
    .execute(db)
    .await?;
    Ok(())
}

/// The lines of `order_id` in bill order, each with whether its dish is live
/// and in stock. Empty when the order is missing or not `user_id`'s.
pub async fn reorder_lines(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    order_id: Uuid,
) -> sqlx::Result<Vec<ReorderLine>> {
    sqlx::query_as(
        "SELECT oi.menu_item_id, oi.name, oi.quantity,
                (m.archived_at IS NULL AND NOT m.sold_out) AS available
         FROM order_items oi
         JOIN orders o ON o.id = oi.order_id
         JOIN menu_items m ON m.id = oi.menu_item_id
         WHERE oi.order_id = $1 AND o.user_id = $2
         ORDER BY oi.line_number",
    )
    .bind(order_id)
    .bind(user_id)
    .fetch_all(db)
    .await
}

pub async fn list_summaries(db: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<OrderSummaryDto>> {
    sqlx::query_as(
        "SELECT o.id, o.status, o.total_paise, o.created_at,
                (SELECT COALESCE(sum(oi.quantity), 0)::int
                 FROM order_items oi WHERE oi.order_id = o.id) AS item_count
         FROM orders o
         WHERE o.user_id = $1
         ORDER BY o.created_at DESC, o.id
         LIMIT $2",
    )
    .bind(user_id)
    .bind(ORDER_HISTORY_LIMIT)
    .fetch_all(db)
    .await
}

/// The order with its items, only if it belongs to `user_id`.
pub async fn find_order(db: &PgPool, user_id: Uuid, id: Uuid) -> sqlx::Result<Option<OrderDto>> {
    let order: Option<OrderDto> = sqlx::query_as(
        "SELECT id, status, total_paise, created_at, delivery_name, phone, address, note
         FROM orders WHERE id = $1 AND user_id = $2",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;

    let Some(mut order) = order else {
        return Ok(None);
    };
    order.items = sqlx::query_as::<_, OrderItemDto>(
        "SELECT menu_item_id, name, unit_price_paise, quantity,
                unit_price_paise * quantity AS line_total_paise
         FROM order_items WHERE order_id = $1
         ORDER BY line_number",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    Ok(Some(order))
}
