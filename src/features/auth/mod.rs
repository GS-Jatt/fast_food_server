pub mod extract;
mod handlers;
pub mod model;
pub mod password;
mod repository;
pub mod token;

use axum::{
    Router,
    routing::{get, post},
};

use crate::shared::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/signup", post(handlers::signup))
        .route("/auth/login", post(handlers::login))
        .route("/auth/me", get(handlers::me))
}
