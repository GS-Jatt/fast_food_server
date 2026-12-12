use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use super::model::{
    DeliveryDetails, OrderDto, OrderItemDto, OrderStatus, OrderSummaryDto, ReorderLine, Viewer,
};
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

/// Columns of `OrderDto`, read from `orders o` joined to its `users u`.
const ORDER_COLUMNS: &str =
    "o.id, o.status, o.total_paise, o.created_at, o.delivery_name, o.phone, o.address, o.note";

/// Most orders the kitchen board shows at once.
const BOARD_LIMIT: i64 = 200;

/// The order with its items, if `viewer` may read it.
pub async fn find_order(db: &PgPool, viewer: Viewer, id: Uuid) -> sqlx::Result<Option<OrderDto>> {
    let sql = format!(
        "SELECT {ORDER_COLUMNS}
         FROM orders o JOIN users u ON u.id = o.user_id
         WHERE o.id = $1
           AND ($2::uuid IS NULL OR o.user_id = $2)
           AND (NOT $3 OR u.is_demo)"
    );
    let order: Option<OrderDto> = sqlx::query_as(&sql)
        .bind(id)
        .bind(viewer.owner())
        .bind(viewer.demo_only())
        .fetch_optional(db)
        .await?;
    let Some(mut order) = order else {
        return Ok(None);
    };
    order.items = items_by_order(db, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    Ok(Some(order))
}

/// The kitchen board: orders still in progress, oldest first, then those
/// finished in the last day, newest first; optionally one status only.
/// Finished orders fill whatever the cap leaves, so they never push a
/// waiting order off the board.
pub async fn list_board(
    db: &PgPool,
    demo_only: bool,
    status: Option<OrderStatus>,
) -> sqlx::Result<Vec<OrderDto>> {
    let active: Vec<&str> = OrderStatus::active()
        .into_iter()
        .map(OrderStatus::as_str)
        .collect();
    let sql = format!(
        "SELECT {ORDER_COLUMNS}
         FROM orders o JOIN users u ON u.id = o.user_id
         WHERE (NOT $1 OR u.is_demo)
           AND ($2::text IS NULL OR o.status = $2)
           AND (o.status = ANY($3) OR o.updated_at > now() - interval '24 hours')
         ORDER BY o.status = ANY($3) DESC,
                  CASE WHEN o.status = ANY($3) THEN o.created_at END,
                  o.created_at DESC, o.id
         LIMIT $4"
    );
    let mut orders: Vec<OrderDto> = sqlx::query_as(&sql)
        .bind(demo_only)
        .bind(status.map(OrderStatus::as_str))
        .bind(active)
        .bind(BOARD_LIMIT)
        .fetch_all(db)
        .await?;

    let ids: Vec<Uuid> = orders.iter().map(|order| order.id).collect();
    let mut items = items_by_order(db, &ids).await?;
    for order in &mut orders {
        order.items = items.remove(&order.id).unwrap_or_default();
    }
    Ok(orders)
}

#[derive(sqlx::FromRow)]
struct OrderItemRow {
    order_id: Uuid,
    #[sqlx(flatten)]
    item: OrderItemDto,
}

/// Items of every order in `ids`, in bill order, in one round trip.
async fn items_by_order(
    db: &PgPool,
    ids: &[Uuid],
) -> sqlx::Result<HashMap<Uuid, Vec<OrderItemDto>>> {
    let rows: Vec<OrderItemRow> = sqlx::query_as(
        "SELECT order_id, menu_item_id, name, unit_price_paise, quantity,
                unit_price_paise * quantity AS line_total_paise
         FROM order_items WHERE order_id = ANY($1)
         ORDER BY order_id, line_number",
    )
    .bind(ids)
    .fetch_all(db)
    .await?;
    let mut by_order: HashMap<Uuid, Vec<OrderItemDto>> = HashMap::new();
    for row in rows {
        by_order.entry(row.order_id).or_default().push(row.item);
    }
    Ok(by_order)
}

/// Who an order belongs to and when it last moved, for its event.
#[derive(sqlx::FromRow)]
pub struct StatusChange {
    pub user_id: Uuid,
    pub owner_is_demo: bool,
    pub updated_at: DateTime<Utc>,
}

/// Moves the order to `target` only if it is in one of `from`, in a single
/// conditional statement, so of two staff moving the same order at once
/// exactly one succeeds. `None` when nothing moved: the order is missing,
/// hidden from demo staff, or already elsewhere.
pub async fn set_status(
    db: &PgPool,
    id: Uuid,
    target: OrderStatus,
    from: &[OrderStatus],
    demo_only: bool,
) -> sqlx::Result<Option<StatusChange>> {
    let from: Vec<&str> = from.iter().map(|status| status.as_str()).collect();
    sqlx::query_as(
        "UPDATE orders o SET status = $2, updated_at = now()
         FROM users u
         WHERE o.id = $1 AND u.id = o.user_id
           AND o.status = ANY($3)
           AND (NOT $4 OR u.is_demo)
         RETURNING o.user_id, u.is_demo AS owner_is_demo, o.updated_at",
    )
    .bind(id)
    .bind(target.as_str())
    .bind(from)
    .bind(demo_only)
    .fetch_optional(db)
    .await
}
