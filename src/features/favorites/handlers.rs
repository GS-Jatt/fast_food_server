use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};

use super::repository;
use crate::{
    features::{auth::extract::AuthUser, menu::model::MenuItemDto},
    shared::{
        error::{AppError, AppResult},
        state::AppState,
    },
};

pub async fn list_favorites(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> AppResult<Json<Vec<MenuItemDto>>> {
    Ok(Json(repository::list(&state.db, user.id).await?))
}

/// Idempotent: saving a dish twice keeps one favourite.
pub async fn add_favorite(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(menu_item_id): Path<i32>,
) -> AppResult<StatusCode> {
    if repository::add(&state.db, user.id, menu_item_id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::NotFound)
    }
}

/// Idempotent: removing a dish that isn't saved still succeeds.
pub async fn remove_favorite(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(menu_item_id): Path<i32>,
) -> AppResult<StatusCode> {
    repository::remove(&state.db, user.id, menu_item_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
