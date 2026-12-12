mod handlers;
pub mod model;
pub mod repository;

use axum::{Router, routing::get};

use crate::shared::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/cart", get(handlers::get_cart).put(handlers::put_cart))
}
