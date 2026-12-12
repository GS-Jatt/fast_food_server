#![allow(dead_code)]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use std::sync::Arc;

use fast_food_server::{app, features::auth::token::JwtKeys, shared::state::AppState};
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

pub const TEST_JWT_SECRET: &[u8] = b"test-secret-that-is-at-least-32-bytes-long";

pub fn app(pool: PgPool) -> Router {
    let state = AppState {
        db: pool,
        jwt: Arc::new(JwtKeys::new(TEST_JWT_SECRET).unwrap()),
    };
    app::router(state, vec![])
}

/// Sends one request through the router and returns the status and the JSON
/// body (`Value::Null` when the body is empty or not JSON).
pub async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let req = match body {
        Some(json) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

pub const TEST_PASSWORD: &str = "correct horse battery";

/// Signs up a fresh customer and returns `(token, user json)`.
pub async fn signup(app: &Router, email: &str) -> (String, Value) {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/auth/signup",
        None,
        Some(serde_json::json!({ "name": "Test User", "email": email, "password": TEST_PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "signup failed: {body}");
    (
        body["token"].as_str().unwrap().to_owned(),
        body["user"].clone(),
    )
}

/// Id of a seeded menu item by name.
pub async fn item_id(pool: &PgPool, name: &str) -> i32 {
    sqlx::query_scalar("SELECT id FROM menu_items WHERE name = $1")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}
