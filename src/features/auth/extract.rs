use std::time::SystemTime;

use axum::{
    extract::{FromRequestParts, Query},
    http::{header, request::Parts},
};
use serde::Deserialize;

use super::{
    model::{Role, UserDto},
    repository,
    token::Claims,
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
        let token = bearer(parts).ok_or(AppError::Unauthorized)?;
        let claims = state.jwt.verify(token)?;
        Ok(AuthUser(user_for_claims(state, &claims).await?))
    }
}

/// Like `AuthUser`, but also accepts `?token=`, because a browser
/// `EventSource` cannot send headers. Use only on event streams: a token in a
/// URL can end up in proxy logs.
pub struct TokenUser {
    pub user: UserDto,
    /// When the token expires; a stream opened with it must end by then.
    pub expires_at: SystemTime,
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

impl FromRequestParts<AppState> for TokenUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> AppResult<Self> {
        let token = match bearer(parts) {
            Some(token) => token.to_owned(),
            None => Query::<TokenQuery>::try_from_uri(&parts.uri)
                .ok()
                .and_then(|Query(query)| query.token)
                .ok_or(AppError::Unauthorized)?,
        };
        let claims = state.jwt.verify(&token)?;
        Ok(TokenUser {
            user: user_for_claims(state, &claims).await?,
            expires_at: claims.expires_at(),
        })
    }
}

fn bearer(parts: &Parts) -> Option<&str> {
    parts
        .headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

/// The user a verified token was issued to; the row is read fresh, so a
/// deleted account or changed role takes effect immediately.
async fn user_for_claims(state: &AppState, claims: &Claims) -> AppResult<UserDto> {
    repository::find_user(&state.db, claims.sub)
        .await?
        .ok_or(AppError::Unauthorized)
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
