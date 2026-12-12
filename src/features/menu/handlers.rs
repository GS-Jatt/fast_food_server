use axum::{
    Json,
    extract::{Path, Query, State},
};

use super::{
    model::{CategoryDto, MenuItemDto, MenuQuery},
    repository,
};
use crate::shared::{error::AppResult, state::AppState};

pub async fn list_categories(State(state): State<AppState>) -> AppResult<Json<Vec<CategoryDto>>> {
    Ok(Json(repository::list_categories(&state.db).await?))
}

pub async fn list_menu(
    State(state): State<AppState>,
    Query(query): Query<MenuQuery>,
) -> AppResult<Json<Vec<MenuItemDto>>> {
    let search = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty());
    Ok(Json(
        repository::list_items(&state.db, query.category, search).await?,
    ))
}

pub async fn get_menu_item(
    State(state): State<AppState>,
    Path(id): Path<i32>,
) -> AppResult<Json<MenuItemDto>> {
    Ok(Json(repository::find_item(&state.db, id).await?))
}
