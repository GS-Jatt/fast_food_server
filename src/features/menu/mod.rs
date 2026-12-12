mod handlers;
pub mod model;
pub(crate) mod repository;

use axum::{Router, routing::get};

use crate::shared::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/categories", get(handlers::list_categories))
        .route("/menu", get(handlers::list_menu))
        .route("/menu/{id}", get(handlers::get_menu_item))
}
