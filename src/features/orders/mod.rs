mod handlers;
pub mod model;
mod repository;

use axum::{
    Router,
    routing::{get, post},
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
}
