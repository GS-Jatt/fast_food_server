use axum::extract::{FromRequest, rejection::JsonRejection};

use super::error::AppError;

/// `axum::Json`, but a malformed body becomes our `{"error": ...}` 400
/// instead of axum's plain-text 422.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct AppJson<T>(pub T);

impl From<JsonRejection> for AppError {
    fn from(rejection: JsonRejection) -> Self {
        AppError::BadRequest(rejection.body_text())
    }
}
