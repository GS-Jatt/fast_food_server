mod common;

use axum::http::StatusCode;
use common::{app, call};
use sqlx::PgPool;

#[sqlx::test]
async fn health_returns_ok(pool: PgPool) {
    let app = app(pool);
    let (status, _) = call(&app, "GET", "/", None, None).await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test]
async fn unknown_route_is_404(pool: PgPool) {
    let app = app(pool);
    let (status, _) = call(&app, "GET", "/api/v1/nope", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
