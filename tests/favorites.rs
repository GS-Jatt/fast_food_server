mod common;

use axum::http::StatusCode;
use common::{app, call, item_id, signup};
use serde_json::Value;
use sqlx::PgPool;

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect()
}

#[sqlx::test]
async fn favorites_require_auth(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (status, _) = call(&app, "GET", "/api/v1/favorites", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let uri = format!("/api/v1/favorites/{margherita}");
    let (status, _) = call(&app, "PUT", &uri, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn add_list_remove_favorite(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let lassi = item_id(&pool, "Mango Lassi").await;
    let app = app(pool);
    let (token, _) = signup(&app, "fav@example.com").await;

    for id in [margherita, margherita, lassi] {
        let (status, _) = call(
            &app,
            "PUT",
            &format!("/api/v1/favorites/{id}"),
            Some(&token),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (status, list) = call(&app, "GET", "/api/v1/favorites", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        names(&list),
        ["Mango Lassi", "Margherita"],
        "newest first, no duplicates"
    );
    assert_eq!(list[1]["pricePaise"], 24900);
    assert!(list[1]["imageUrl"].is_string());

    for _ in 0..2 {
        let uri = format!("/api/v1/favorites/{margherita}");
        let (status, _) = call(&app, "DELETE", &uri, Some(&token), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (_, list) = call(&app, "GET", "/api/v1/favorites", Some(&token), None).await;
    assert_eq!(names(&list), ["Mango Lassi"]);
}

#[sqlx::test]
async fn favorite_unknown_item_is_404(pool: PgPool) {
    let app = app(pool);
    let (token, _) = signup(&app, "fav404@example.com").await;
    let (status, _) = call(&app, "PUT", "/api/v1/favorites/999999", Some(&token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&app, "PUT", "/api/v1/favorites/abc", Some(&token), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn archived_items_drop_out_of_favorites(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool.clone());
    let (token, _) = signup(&app, "favarch@example.com").await;
    let uri = format!("/api/v1/favorites/{margherita}");
    call(&app, "PUT", &uri, Some(&token), None).await;
    sqlx::query("UPDATE menu_items SET archived_at = now() WHERE id = $1")
        .bind(margherita)
        .execute(&pool)
        .await
        .unwrap();

    let (_, list) = call(&app, "GET", "/api/v1/favorites", Some(&token), None).await;
    assert_eq!(list, serde_json::json!([]));
    let (status, _) = call(&app, "PUT", &uri, Some(&token), None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "an archived item can't be favourited"
    );
}

#[sqlx::test]
async fn favorites_are_per_user(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (asha, _) = signup(&app, "asha@example.com").await;
    let (ravi, _) = signup(&app, "ravi@example.com").await;
    let uri = format!("/api/v1/favorites/{margherita}");
    call(&app, "PUT", &uri, Some(&asha), None).await;

    let (_, list) = call(&app, "GET", "/api/v1/favorites", Some(&ravi), None).await;
    assert_eq!(list, serde_json::json!([]));
}
