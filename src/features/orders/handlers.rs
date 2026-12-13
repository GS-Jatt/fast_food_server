use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{
        IntoResponse,
        sse::{Event, Sse},
    },
};
use tokio_stream::Stream;
use uuid::Uuid;

use super::{
    model::{
        BoardQuery, OrderDto, OrderStatus, OrderSummaryDto, PlaceOrderRequest, ReorderDto,
        StatusUpdate, Viewer, merge_into_cart,
    },
    repository,
};
use crate::{
    features::{
        auth::{
            extract::{AuthUser, Staff, TokenUser},
            model::Role,
        },
        cart::{self, model::CartEntry},
    },
    shared::{
        error::{AppError, AppResult},
        events::{OrderEvent, OrderEventKind},
        extract::AppJson,
        state::AppState,
    },
};

/// Turns the caller's server-side cart into an order. Prices come from the
/// menu; the cart row stays locked until the cart is emptied, so a double
/// submit creates one order.
pub async fn place_order(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    AppJson(request): AppJson<PlaceOrderRequest>,
) -> AppResult<(StatusCode, Json<OrderDto>)> {
    let delivery = request.validate()?;

    let mut tx = state.db.begin().await?;
    cart::repository::lock(&mut tx, user.id).await?;
    let lines = cart::repository::load_lines(&mut *tx, user.id).await?;

    if lines.is_empty() {
        return Err(AppError::BadRequest("cart is empty".to_owned()));
    }
    if let Some(sold_out) = lines.iter().find(|line| line.sold_out) {
        return Err(AppError::Conflict(format!("{} is sold out", sold_out.name)));
    }
    let total: i64 = lines
        .iter()
        .map(|line| i64::from(line.unit_price_paise) * i64::from(line.quantity))
        .sum();
    let total = i32::try_from(total)
        .map_err(|_| AppError::BadRequest("order total is too large".to_owned()))?;

    let order_id = repository::insert_order(&mut *tx, user.id, &delivery, total).await?;
    repository::insert_items(&mut *tx, order_id, &lines).await?;
    cart::repository::save(&mut *tx, user.id, &[]).await?;
    tx.commit().await?;

    let order = repository::find_order(&state.db, Viewer::Owner(user.id), order_id)
        .await?
        .ok_or_else(|| AppError::Internal("order vanished after insert".to_owned()))?;
    state.events.publish(OrderEvent {
        kind: OrderEventKind::Placed,
        order_id,
        status: order.status.clone(),
        delivery_name: order.delivery_name.clone(),
        at: order.created_at,
        user_id: user.id,
        from_demo: user.is_demo,
    });
    Ok((StatusCode::CREATED, Json(order)))
}

pub async fn list_orders(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> AppResult<Json<Vec<OrderSummaryDto>>> {
    Ok(Json(repository::list_summaries(&state.db, user.id).await?))
}

/// Customers read their own orders, staff any order (demo staff only demo
/// orders). Anything else is not found, never forbidden, so ids can't be
/// probed.
pub async fn get_order(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<OrderDto>> {
    repository::find_order(&state.db, Viewer::of(&user), id)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
}

/// Adds a past order's dishes to the caller's bill, merged with what is
/// already there. Dishes that are sold out, archived or past the bill's line
/// limit are left out and named in `skipped`. Another user's order is 404.
pub async fn reorder(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<ReorderDto>> {
    let mut tx = state.db.begin().await?;
    let ordered = repository::reorder_lines(&mut *tx, user.id, id).await?;
    if ordered.is_empty() {
        return Err(AppError::NotFound);
    }

    cart::repository::lock(&mut tx, user.id).await?;
    let entries = cart::repository::load_lines(&mut *tx, user.id)
        .await?
        .iter()
        .map(|line| CartEntry {
            menu_item_id: line.menu_item_id,
            quantity: line.quantity,
        })
        .collect();
    let (entries, skipped) = merge_into_cart(entries, &ordered);
    let added = ordered.len() - skipped.len();
    cart::repository::save(&mut *tx, user.id, &entries).await?;
    let cart = cart::repository::load_lines(&mut *tx, user.id)
        .await?
        .into();
    tx.commit().await?;

    Ok(Json(ReorderDto {
        cart,
        added,
        skipped,
    }))
}

/// The kitchen board for staff; `?status=` narrows it to one status.
pub async fn kitchen_orders(
    State(state): State<AppState>,
    Staff(staff): Staff,
    Query(query): Query<BoardQuery>,
) -> AppResult<Json<Vec<OrderDto>>> {
    let status = query
        .status
        .map(|text| {
            OrderStatus::parse(&text)
                .ok_or_else(|| AppError::BadRequest(format!("unknown status {text:?}")))
        })
        .transpose()?;
    Ok(Json(
        repository::list_board(&state.db, staff.is_demo, status).await?,
    ))
}

/// Moves an order one step forward, or cancels it before it leaves the
/// kitchen. 409 when the order is not where that move starts, including when
/// another staff member moved it first.
pub async fn update_status(
    State(state): State<AppState>,
    Staff(staff): Staff,
    Path(id): Path<Uuid>,
    AppJson(update): AppJson<StatusUpdate>,
) -> AppResult<Json<OrderDto>> {
    let target = update.status;
    let moved = repository::set_status(
        &state.db,
        id,
        target,
        &target.allowed_previous(),
        staff.is_demo,
    )
    .await?;
    let order = repository::find_order(&state.db, Viewer::of(&staff), id)
        .await?
        .ok_or(AppError::NotFound)?;
    let Some(change) = moved else {
        return Err(AppError::Conflict(format!(
            "order is {}, so it can't become {}",
            order.status,
            target.as_str()
        )));
    };
    state.events.publish(OrderEvent {
        kind: OrderEventKind::StatusChanged,
        order_id: id,
        status: target.as_str().to_owned(),
        delivery_name: order.delivery_name.clone(),
        at: change.updated_at,
        user_id: change.user_id,
        from_demo: change.owner_is_demo,
    });
    Ok(Json(order))
}

/// Live events for one order: its owner, or staff allowed to read it. Takes
/// `?token=` because `EventSource` cannot send headers; ends when the token
/// expires.
pub async fn order_events(
    State(state): State<AppState>,
    TokenUser { user, expires_at }: TokenUser,
    Path(id): Path<Uuid>,
) -> AppResult<Sse<impl Stream<Item = Result<Event, axum::Error>>>> {
    repository::find_order(&state.db, Viewer::of(&user), id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(state
        .events
        .stream(expires_at, move |event| event.order_id == id))
}

/// Live events for the kitchen board, ending when the token expires. Demo
/// staff hear only about demo accounts' orders.
pub async fn kitchen_events(
    State(state): State<AppState>,
    TokenUser { user, expires_at }: TokenUser,
) -> AppResult<impl IntoResponse> {
    if user.role != Role::Staff {
        return Err(AppError::Forbidden);
    }
    let demo_only = Viewer::of(&user).demo_only();
    Ok(state
        .events
        .stream(expires_at, move |event| !demo_only || event.from_demo))
}
