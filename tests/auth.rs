mod common;

use axum::http::StatusCode;
use common::{TEST_PASSWORD, app, call, signup};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test]
async fn signup_returns_token_and_user(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/auth/signup",
        None,
        Some(json!({ "name": "Asha", "email": "asha@example.com", "password": TEST_PASSWORD })),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert!(!body["token"].as_str().unwrap().is_empty());
    assert_eq!(body["user"]["name"], "Asha");
    assert_eq!(body["user"]["email"], "asha@example.com");
    assert_eq!(body["user"]["role"], "customer");
    assert!(body["user"]["id"].is_string());
    let raw = body.to_string().to_lowercase();
    assert!(
        !raw.contains("password"),
        "response leaks a password field: {raw}"
    );
}

#[sqlx::test]
async fn password_is_stored_hashed(pool: PgPool) {
    let app = app(pool.clone());
    signup(&app, "hash@example.com").await;
    let stored: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE email = $1")
        .bind("hash@example.com")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(stored.starts_with("$argon2id$"), "not argon2id: {stored}");
    assert!(!stored.contains(TEST_PASSWORD));
}

#[sqlx::test]
async fn email_is_trimmed_and_case_insensitive(pool: PgPool) {
    let app = app(pool);
    let (_, user) = signup(&app, "  Sam@Mail.com ").await;
    assert_eq!(user["email"], "Sam@Mail.com");

    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "sam@mail.com", "password": TEST_PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/auth/signup",
        None,
        Some(json!({ "name": "Sam", "email": "SAM@mail.com", "password": TEST_PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[sqlx::test]
async fn duplicate_email_is_409(pool: PgPool) {
    let app = app(pool);
    signup(&app, "dup@example.com").await;
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/auth/signup",
        None,
        Some(json!({ "name": "Dup", "email": "dup@example.com", "password": TEST_PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "an account with this email already exists");
}

#[sqlx::test]
async fn login_returns_token_and_user(pool: PgPool) {
    let app = app(pool);
    let (_, user) = signup(&app, "login@example.com").await;
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "login@example.com", "password": TEST_PASSWORD })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body["token"].as_str().unwrap().is_empty());
    assert_eq!(body["user"]["id"], user["id"]);
}

#[sqlx::test]
async fn wrong_password_and_unknown_email_get_the_same_401(pool: PgPool) {
    let app = app(pool);
    signup(&app, "known@example.com").await;
    for (email, password) in [
        ("known@example.com", "wrong password!"),
        ("nobody@example.com", TEST_PASSWORD),
    ] {
        let (status, body) = call(
            &app,
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": email, "password": password })),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{email}");
        assert_eq!(body["error"], "invalid email or password", "{email}");
    }
}

#[sqlx::test]
async fn invalid_signup_fields_are_400(pool: PgPool) {
    let app = app(pool);
    let long_name = "x".repeat(81);
    let cases = [
        json!({ "name": "A", "email": "a@example.com", "password": "short12" }),
        json!({ "name": "A", "email": "a@example.com", "password": "p".repeat(129) }),
        json!({ "name": "", "email": "a@example.com", "password": TEST_PASSWORD }),
        json!({ "name": long_name, "email": "a@example.com", "password": TEST_PASSWORD }),
        json!({ "name": "A", "email": "not-an-email", "password": TEST_PASSWORD }),
    ];
    for case in cases {
        let (status, body) = call(
            &app,
            "POST",
            "/api/v1/auth/signup",
            None,
            Some(case.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{case}");
        assert!(body["error"].is_string(), "{case}");
    }
}

#[sqlx::test]
async fn malformed_body_is_400_with_error_json(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/auth/signup",
        None,
        Some(json!({ "email": "missing-name@example.com" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].is_string());
}

#[sqlx::test]
async fn me_returns_user(pool: PgPool) {
    let app = app(pool);
    let (token, user) = signup(&app, "me@example.com").await;
    let (status, body) = call(&app, "GET", "/api/v1/auth/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, user);
}

#[sqlx::test]
async fn me_without_token_is_401(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(&app, "GET", "/api/v1/auth/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "unauthorized");
}

#[sqlx::test]
async fn me_with_garbage_token_is_401(pool: PgPool) {
    let app = app(pool);
    let (status, _) = call(&app, "GET", "/api/v1/auth/me", Some("not.a.token"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn me_with_token_signed_by_another_secret_is_401(pool: PgPool) {
    let app = app(pool);
    let (_, user) = signup(&app, "forged@example.com").await;
    let other = fast_food_server::features::auth::token::JwtKeys::new(
        b"a-completely-different-secret-of-32-bytes",
    )
    .unwrap();
    let id = user["id"].as_str().unwrap().parse().unwrap();
    let forged = other
        .issue(id, fast_food_server::features::auth::model::Role::Staff)
        .unwrap();
    let (status, _) = call(&app, "GET", "/api/v1/auth/me", Some(&forged), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn me_with_expired_token_is_401(pool: PgPool) {
    let app = app(pool);
    let (_, user) = signup(&app, "expired@example.com").await;
    let expired = jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &json!({ "sub": user["id"], "role": "customer", "exp": 1_000_000_000 }),
        &jsonwebtoken::EncodingKey::from_secret(common::TEST_JWT_SECRET).unwrap(),
    )
    .unwrap();
    let (status, _) = call(&app, "GET", "/api/v1/auth/me", Some(&expired), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn me_for_deleted_user_is_401(pool: PgPool) {
    let app = app(pool.clone());
    let (token, user) = signup(&app, "gone@example.com").await;
    sqlx::query("DELETE FROM users WHERE id = $1::uuid")
        .bind(user["id"].as_str().unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = call(&app, "GET", "/api/v1/auth/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
