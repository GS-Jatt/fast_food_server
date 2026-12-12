use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use super::{
    model::{CategoryDto, MenuItemDto, MenuItemFields, MenuQuery},
    repository,
};
use crate::{
    features::auth::extract::Staff,
    shared::{
        error::{AppError, AppResult},
        extract::AppJson,
        state::AppState,
    },
};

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

/// Every live dish, sold out included, for the staff menu editor.
pub async fn admin_list_menu(
    State(state): State<AppState>,
    Staff(_): Staff,
) -> AppResult<Json<Vec<MenuItemDto>>> {
    Ok(Json(repository::list_items(&state.db, None, None).await?))
}

pub async fn create_menu_item(
    State(state): State<AppState>,
    Staff(_): Staff,
    AppJson(fields): AppJson<MenuItemFields>,
) -> AppResult<(StatusCode, Json<MenuItemDto>)> {
    let item = fields.into_new()?;
    let created = repository::insert_item(&state.db, &item)
        .await
        .map_err(write_error)?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn update_menu_item(
    State(state): State<AppState>,
    Staff(_): Staff,
    Path(id): Path<i32>,
    AppJson(fields): AppJson<MenuItemFields>,
) -> AppResult<Json<MenuItemDto>> {
    let fields = fields.validate()?;
    let updated = repository::update_item(&state.db, id, &fields)
        .await
        .map_err(write_error)?;
    Ok(Json(updated))
}

/// Removing a dish archives it: past orders still name it.
pub async fn archive_menu_item(
    State(state): State<AppState>,
    Staff(_): Staff,
    Path(id): Path<i32>,
) -> AppResult<StatusCode> {
    if repository::archive_item(&state.db, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::NotFound)
    }
}

/// The two constraint failures a staff edit can cause, in the caller's terms.
fn write_error(err: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(db_err) = &err {
        match db_err.constraint() {
            Some("menu_items_live_name_key") => {
                return AppError::Conflict(
                    "a dish with this name is already on the menu".to_owned(),
                );
            }
            Some("menu_items_category_id_fkey") => {
                return AppError::BadRequest("unknown category".to_owned());
            }
            _ => {}
        }
    }
    err.into()
}
