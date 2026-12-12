use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};

use super::{
    model::{Role, UserDto},
    repository,
};
use crate::shared::{
    error::{AppError, AppResult},
    state::AppState,
};

/// The signed-in caller. Requires a valid `Authorization: Bearer` token for a
/// user that still exists; the user row is read fresh, so a deleted account or
/// changed role takes effect immediately.
pub struct AuthUser(pub UserDto);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Self> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .ok_or(AppError::Unauthorized)?;
        let claims = state.jwt.verify(token)?;
        let user = repository::find_user(&state.db, claims.sub)
            .await?
            .ok_or(AppError::Unauthorized)?;
        Ok(AuthUser(user))
    }
}

/// A signed-in staff member: 401 without a valid token, 403 for a customer.
pub struct Staff(pub UserDto);

impl FromRequestParts<AppState> for Staff {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Self> {
        let AuthUser(user) = AuthUser::from_request_parts(parts, state).await?;
        if user.role != Role::Staff {
            return Err(AppError::Forbidden);
        }
        Ok(Staff(user))
    }
}
