#![allow(dead_code)]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use std::sync::Arc;

use fast_food_server::{
    app,
    features::auth::token::JwtKeys,
    shared::{events::EventBus, state::AppState},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

pub const TEST_JWT_SECRET: &[u8] = b"test-secret-that-is-at-least-32-bytes-long";

pub fn app(pool: PgPool) -> Router {
    let state = AppState {
        db: pool,
        jwt: Arc::new(JwtKeys::new(TEST_JWT_SECRET).unwrap()),
        events: EventBus::new(),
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

/// A real (non-demo) staff member: signed up, then promoted in the database.
pub async fn real_staff(app: &Router, pool: &PgPool, email: &str) -> String {
    let (token, _) = signup(app, email).await;
    sqlx::query("UPDATE users SET role = 'staff' WHERE email = $1")
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
    token
}

/// Id of a seeded menu item by name.
pub async fn item_id(pool: &PgPool, name: &str) -> i32 {
    sqlx::query_scalar("SELECT id FROM menu_items WHERE name = $1")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Valid delivery details for placing an order.
pub fn delivery() -> Value {
    json!({
        "deliveryName": "Asha Rao",
        "phone": "+91 98765-43210",
        "address": "12 MG Road, Bengaluru",
        "note": "Ring twice"
    })
}

/// Replaces the caller's bill with `items`.
pub async fn fill_cart(app: &Router, token: &str, items: Value) {
    let (status, body) = call(
        app,
        "PUT",
        "/api/v1/cart",
        Some(token),
        Some(json!({ "items": items })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// Fills the bill with `items`, places the order and returns its id.
pub async fn place(app: &Router, token: &str, items: Value) -> String {
    fill_cart(app, token, items).await;
    let (status, order) = call(app, "POST", "/api/v1/orders", Some(token), Some(delivery())).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    order["id"].as_str().unwrap().to_owned()
}
