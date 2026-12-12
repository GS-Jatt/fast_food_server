mod common;

use axum::http::StatusCode;
use common::{app, call};
use serde_json::Value;
use sqlx::PgPool;

fn items(body: &Value) -> &Vec<Value> {
    body.as_array().expect("expected a JSON array")
}

#[sqlx::test]
async fn categories_are_ordered(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(&app, "GET", "/api/v1/categories", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let categories = items(&body);
    assert_eq!(categories.len(), 6);
    assert_eq!(categories[0]["name"], "Pizza");
    assert!(categories[0]["sortOrder"].is_number());
}

#[sqlx::test]
async fn menu_lists_items_with_camel_case_fields(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(&app, "GET", "/api/v1/menu", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let first = &items(&body)[0];
    for field in [
        "id",
        "categoryId",
        "name",
        "description",
        "pricePaise",
        "imageUrl",
        "ingredients",
        "isVeg",
        "soldOut",
    ] {
        assert!(!first[field].is_null(), "missing field {field}");
    }
}

#[sqlx::test]
async fn menu_filters_by_category(pool: PgPool) {
    let app = app(pool);
    let (_, categories) = call(&app, "GET", "/api/v1/categories", None, None).await;
    let burgers = items(&categories)
        .iter()
        .find(|c| c["name"] == "Burgers")
        .unwrap()["id"]
        .as_i64()
        .unwrap();

    let (status, body) = call(
        &app,
        "GET",
        &format!("/api/v1/menu?category={burgers}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let list = items(&body);
    assert!(!list.is_empty());
    assert!(list.iter().all(|item| item["categoryId"] == burgers));
}

#[sqlx::test]
async fn menu_search_matches_ingredient_case_insensitive(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(&app, "GET", "/api/v1/menu?q=MOZZ", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let list = items(&body);
    assert!(!list.is_empty());
    for item in list {
        let name = item["name"].as_str().unwrap().to_lowercase();
        let in_ingredients = item["ingredients"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i.as_str().unwrap().to_lowercase().contains("mozz"));
        assert!(
            name.contains("mozz") || in_ingredients,
            "{name} does not match"
        );
    }
}

#[sqlx::test]
async fn archived_item_is_hidden(pool: PgPool) {
    let id: i32 = sqlx::query_scalar(
        "UPDATE menu_items SET archived_at = now() WHERE name = 'Margherita' RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let app = app(pool);

    let (_, body) = call(&app, "GET", "/api/v1/menu", None, None).await;
    assert!(items(&body).iter().all(|item| item["id"] != id));

    let (status, _) = call(&app, "GET", &format!("/api/v1/menu/{id}"), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn menu_item_by_id(pool: PgPool) {
    let app = app(pool);
    let (_, body) = call(&app, "GET", "/api/v1/menu", None, None).await;
    let id = items(&body)[0]["id"].as_i64().unwrap();
    let (status, item) = call(&app, "GET", &format!("/api/v1/menu/{id}"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(item["id"], id);
}

#[sqlx::test]
async fn unknown_item_is_404(pool: PgPool) {
    let app = app(pool);
    let (status, body) = call(&app, "GET", "/api/v1/menu/999999", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not found");
}

#[sqlx::test]
async fn every_seeded_item_has_an_https_image(pool: PgPool) {
    let app = app(pool);
    let (_, body) = call(&app, "GET", "/api/v1/menu", None, None).await;
    let list = items(&body);
    assert_eq!(list.len(), 30);
    for item in list {
        let url = item["imageUrl"].as_str().unwrap();
        assert!(url.starts_with("https://"), "{} has no image", item["name"]);
    }
}
