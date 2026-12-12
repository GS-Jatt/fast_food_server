use axum::{Json, extract::State};

use super::{
    model::{CartDto, CartUpdate},
    repository,
};
use crate::{
    features::auth::extract::AuthUser,
    shared::{
        error::{AppError, AppResult},
        extract::AppJson,
        state::AppState,
    },
};

pub async fn get_cart(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
) -> AppResult<Json<CartDto>> {
    let lines = repository::load_lines(&state.db, user.id).await?;
    Ok(Json(lines.into()))
}

/// Replaces the whole cart. An empty list empties it.
pub async fn put_cart(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    AppJson(update): AppJson<CartUpdate>,
) -> AppResult<Json<CartDto>> {
    let entries = update.validate()?;

    let requested: Vec<i32> = entries.iter().map(|entry| entry.menu_item_id).collect();
    let live = repository::live_item_ids(&state.db, &requested).await?;
    if let Some(missing) = requested.iter().find(|id| !live.contains(id)) {
        return Err(AppError::BadRequest(format!(
            "menu item {missing} is not available"
        )));
    }

    repository::save(&state.db, user.id, &entries).await?;
    let lines = repository::load_lines(&state.db, user.id).await?;
    Ok(Json(lines.into()))
}
