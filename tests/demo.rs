mod common;

use axum::http::StatusCode;
use common::{app, call};
use fast_food_server::features::auth::repository::purge_demo_users;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn demo(app: &axum::Router, role: &str) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        "/api/v1/auth/demo",
        None,
        Some(json!({ "role": role })),
    )
    .await
}

#[sqlx::test]
async fn demo_customer_gets_token_and_flag(pool: PgPool) {
    let app = app(pool);
    let (status, body) = demo(&app, "customer").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["isDemo"], true);
    assert_eq!(body["user"]["role"], "customer");

    let token = body["token"].as_str().unwrap();
    let (status, me) = call(&app, "GET", "/api/v1/auth/me", Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["id"], body["user"]["id"]);
    assert_eq!(me["isDemo"], true);
}

#[sqlx::test]
async fn demo_staff_has_staff_role(pool: PgPool) {
    let app = app(pool);
    let (status, body) = demo(&app, "staff").await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["role"], "staff");
    assert_eq!(body["user"]["isDemo"], true);
}

#[sqlx::test]
async fn unknown_demo_role_is_400(pool: PgPool) {
    let app = app(pool);
    let (status, _) = demo(&app, "admin").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn signed_up_users_are_not_demo(pool: PgPool) {
    let app = app(pool);
    let (_, user) = common::signup(&app, "real@example.com").await;
    assert_eq!(user["isDemo"], false);
}

#[sqlx::test]
async fn demo_users_cannot_log_in_with_password(pool: PgPool) {
    let app = app(pool);
    let (_, body) = demo(&app, "customer").await;
    let email = body["user"]["email"].as_str().unwrap();
    for password in ["!demo", "", "password123"] {
        let (status, _) = call(
            &app,
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": email, "password": password })),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "password {password:?}");
    }
}

#[sqlx::test]
async fn purge_removes_demo_users_older_than_a_day(pool: PgPool) {
    let app = app(pool.clone());
    let (_, old) = demo(&app, "customer").await;
    let (_, fresh) = demo(&app, "customer").await;
    let (real_token, _) = common::signup(&app, "keep@example.com").await;
    let old_token = old["token"].as_str().unwrap();
    let (status, _) = call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(old_token),
        Some(json!({ "items": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query("UPDATE users SET created_at = now() - interval '25 hours' WHERE id = $1::uuid")
        .bind(old["user"]["id"].as_str().unwrap())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET created_at = now() - interval '25 hours' WHERE NOT is_demo")
        .execute(&pool)
        .await
        .unwrap();

    let removed = purge_demo_users(&pool).await.unwrap();

    assert_eq!(removed, 1);
    let (status, _) = call(&app, "GET", "/api/v1/auth/me", Some(old_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "purged user is gone");
    let carts: i64 = sqlx::query_scalar("SELECT count(*) FROM carts WHERE user_id = $1::uuid")
        .bind(old["user"]["id"].as_str().unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(carts, 0, "cart removed with the user");
    let fresh_token = fresh["token"].as_str().unwrap();
    let (status, _) = call(&app, "GET", "/api/v1/auth/me", Some(fresh_token), None).await;
    assert_eq!(status, StatusCode::OK, "fresh demo user kept");
    let (status, _) = call(&app, "GET", "/api/v1/auth/me", Some(&real_token), None).await;
    assert_eq!(status, StatusCode::OK, "old real user kept");
}

#[sqlx::test]
async fn demo_signups_are_capped_per_hour(pool: PgPool) {
    sqlx::query(
        "INSERT INTO users (name, email, password_hash, is_demo)
         SELECT 'Demo guest', 'demo-' || n || '@demo.invalid', '!demo', true
         FROM generate_series(1, 300) AS n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool);
    let (status, body) = demo(&app, "customer").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert!(body["error"].as_str().unwrap().contains("busy"));
}
