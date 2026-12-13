use axum::{Json, extract::State, http::StatusCode};

use super::{
    extract::AuthUser,
    model::{AuthResponse, DemoRequest, LoginRequest, SignupRequest, UserDto},
    password, repository,
};
use crate::shared::{
    error::{AppError, AppResult},
    extract::AppJson,
    state::AppState,
};

pub async fn signup(
    State(state): State<AppState>,
    AppJson(request): AppJson<SignupRequest>,
) -> AppResult<(StatusCode, Json<AuthResponse>)> {
    let new_user = request.validate()?;
    let password_hash = password::hash(new_user.password).await?;

    let user = repository::insert_user(&state.db, &new_user.name, &new_user.email, &password_hash)
        .await
        .map_err(|err| match err {
            sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
                AppError::Conflict("an account with this email already exists".to_owned())
            }
            other => other.into(),
        })?;

    let token = state.jwt.issue(user.id, user.role)?;
    Ok((StatusCode::CREATED, Json(AuthResponse { token, user })))
}

pub async fn login(
    State(state): State<AppState>,
    AppJson(request): AppJson<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    let credentials = repository::find_credentials(&state.db, request.email.trim()).await?;
    let (user, stored_hash) = match credentials {
        Some(found) => (Some(found.user), Some(found.password_hash)),
        None => (None, None),
    };

    if !password::verify(request.password, stored_hash).await {
        return Err(AppError::InvalidCredentials);
    }
    let user = user.ok_or(AppError::InvalidCredentials)?;
    let token = state.jwt.issue(user.id, user.role)?;
    Ok(Json(AuthResponse { token, user }))
}

/// How many demo accounts may be made per hour, across all visitors, so the
/// open endpoint can't flood the users table.
const DEMO_USERS_PER_HOUR: i64 = 300;

/// Signs the visitor in as a fresh temporary customer or staff member.
pub async fn demo(
    State(state): State<AppState>,
    AppJson(request): AppJson<DemoRequest>,
) -> AppResult<(StatusCode, Json<AuthResponse>)> {
    if repository::count_recent_demo_users(&state.db).await? >= DEMO_USERS_PER_HOUR {
        return Err(AppError::TooManyRequests(
            "the demo is busy, try again in a few minutes".to_owned(),
        ));
    }
    let user = repository::insert_demo_user(&state.db, request.role).await?;
    let token = state.jwt.issue(user.id, user.role)?;
    Ok((StatusCode::CREATED, Json(AuthResponse { token, user })))
}

pub async fn me(AuthUser(user): AuthUser) -> Json<UserDto> {
    Json(user)
}
