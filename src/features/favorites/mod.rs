mod handlers;
mod repository;

use axum::{
    Router,
    routing::{get, put},
};

use crate::shared::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/favorites", get(handlers::list_favorites))
        .route(
            "/favorites/{menu_item_id}",
            put(handlers::add_favorite).delete(handlers::remove_favorite),
        )
}
