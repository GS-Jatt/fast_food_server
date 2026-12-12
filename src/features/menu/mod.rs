mod handlers;
pub mod model;
pub mod repository;

use axum::{
    Router,
    routing::{get, patch},
};

use crate::shared::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/categories", get(handlers::list_categories))
        .route("/menu", get(handlers::list_menu))
        .route("/menu/{id}", get(handlers::get_menu_item))
        .route(
            "/admin/menu",
            get(handlers::admin_list_menu).post(handlers::create_menu_item),
        )
        .route(
            "/admin/menu/{id}",
            patch(handlers::update_menu_item).delete(handlers::archive_menu_item),
        )
}
