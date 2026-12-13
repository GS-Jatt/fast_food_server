mod handlers;
pub mod model;
mod repository;

use axum::{
    Router,
    routing::{get, patch, post},
};

use crate::shared::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/orders",
            get(handlers::list_orders).post(handlers::place_order),
        )
        .route("/orders/{id}", get(handlers::get_order))
        .route("/orders/{id}/reorder", post(handlers::reorder))
        .route("/orders/{id}/events", get(handlers::order_events))
        .route("/admin/orders", get(handlers::kitchen_orders))
        .route("/admin/events", get(handlers::kitchen_events))
        .route("/admin/orders/{id}/status", patch(handlers::update_status))
}
