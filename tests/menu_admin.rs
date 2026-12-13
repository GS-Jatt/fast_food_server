mod common;

use std::time::Duration;

use axum::{Router, http::StatusCode};
use common::{app, call, signup};
use fast_food_server::features::menu::repository::restore_seed_menu;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn demo_staff(app: &Router) -> String {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/auth/demo",
        None,
        Some(json!({ "role": "staff" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["token"].as_str().unwrap().to_owned()
}

async fn category_id(pool: &PgPool, name: &str) -> i32 {
    sqlx::query_scalar("SELECT id FROM categories WHERE name = $1")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn new_dish(category: i32) -> Value {
    json!({
        "categoryId": category,
        "name": "Truffle Fries",
        "description": "Fries with truffle oil and parmesan.",
        "pricePaise": 18900,
        "imageUrl": "https://images.unsplash.com/photo-1630384060421-cb20d0e0649d?w=800",
        "ingredients": ["potato", "truffle oil", "parmesan"],
        "isVeg": true
    })
}

async fn menu_names(app: &Router) -> Vec<String> {
    let (_, menu) = call(app, "GET", "/api/v1/menu", None, None).await;
    menu.as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test]
async fn menu_admin_needs_staff(pool: PgPool) {
    let app = app(pool.clone());
    let (customer, _) = signup(&app, "eater@example.com").await;
    let sides = category_id(&pool, "Sides").await;

    let (status, _) = call(&app, "GET", "/api/v1/admin/menu", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for (method, uri, body) in [
        ("GET", "/api/v1/admin/menu", None),
        ("POST", "/api/v1/admin/menu", Some(new_dish(sides))),
        (
            "PATCH",
            "/api/v1/admin/menu/1",
            Some(json!({ "soldOut": true })),
        ),
        ("DELETE", "/api/v1/admin/menu/1", None),
    ] {
        let (status, _) = call(&app, method, uri, Some(&customer), body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
}

#[sqlx::test]
async fn create_edit_archive_item(pool: PgPool) {
    let app = app(pool.clone());
    let staff = demo_staff(&app).await;
    let sides = category_id(&pool, "Sides").await;

    let (status, created) = call(
        &app,
        "POST",
        "/api/v1/admin/menu",
        Some(&staff),
        Some(new_dish(sides)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["name"], "Truffle Fries");
    assert_eq!(created["soldOut"], false);
    let id = created["id"].as_i64().unwrap();
    assert!(menu_names(&app).await.contains(&"Truffle Fries".to_owned()));

    let uri = format!("/api/v1/admin/menu/{id}");
    let (status, edited) = call(
        &app,
        "PATCH",
        &uri,
        Some(&staff),
        Some(json!({ "pricePaise": 19900, "soldOut": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["pricePaise"], 19900);
    assert_eq!(edited["soldOut"], true);
    assert_eq!(
        edited["name"], "Truffle Fries",
        "fields not sent stay as they were"
    );

    let (status, list) = call(&app, "GET", "/api/v1/admin/menu", Some(&staff), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(list.as_array().unwrap().iter().any(|item| item["id"] == id));

    let (status, _) = call(&app, "DELETE", &uri, Some(&staff), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!menu_names(&app).await.contains(&"Truffle Fries".to_owned()));
    let (status, _) = call(&app, "GET", &format!("/api/v1/menu/{id}"), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&app, "DELETE", &uri, Some(&staff), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "already archived");

    let (status, again) = call(
        &app,
        "POST",
        "/api/v1/admin/menu",
        Some(&staff),
        Some(new_dish(sides)),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "an archived dish's name is free: {again}"
    );
}

#[sqlx::test]
async fn invalid_item_fields_are_400(pool: PgPool) {
    let app = app(pool.clone());
    let staff = demo_staff(&app).await;
    let sides = category_id(&pool, "Sides").await;

    let long_ingredients: Vec<String> = (0..13).map(|i| format!("thing {i}")).collect();
    let cases = [
        ("name", json!("")),
        ("name", json!("x".repeat(81))),
        ("description", json!("x".repeat(301))),
        ("pricePaise", json!(0)),
        ("pricePaise", json!(1_000_001)),
        ("ingredients", json!(long_ingredients)),
        ("ingredients", json!([""])),
        ("ingredients", json!(["x".repeat(41)])),
        ("categoryId", json!(999_999)),
    ];
    for (field, value) in cases {
        let mut dish = new_dish(sides);
        dish[field] = value.clone();
        let (status, body) =
            call(&app, "POST", "/api/v1/admin/menu", Some(&staff), Some(dish)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field} = {value}: {body}");
        assert!(body["error"].is_string(), "{body}");
    }

    let mut missing = new_dish(sides);
    missing.as_object_mut().unwrap().remove("name");
    let (status, _) = call(
        &app,
        "POST",
        "/api/v1/admin/menu",
        Some(&staff),
        Some(missing),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "name is required on create"
    );

    let margherita: i32 = common::item_id(&pool, "Margherita").await;
    let uri = format!("/api/v1/admin/menu/{margherita}");
    let (status, _) = call(
        &app,
        "PATCH",
        &uri,
        Some(&staff),
        Some(json!({ "name": "  " })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "edits follow the same rules"
    );
}

#[sqlx::test]
async fn image_host_must_be_allowed(pool: PgPool) {
    let app = app(pool.clone());
    let staff = demo_staff(&app).await;
    let sides = category_id(&pool, "Sides").await;

    for url in [
        "http://images.unsplash.com/photo.jpg",
        "https://evil.example.com/photo.jpg",
        "https://images.unsplash.com.evil.example.com/photo.jpg",
        "https://images.unsplash.com@evil.example.com/photo.jpg",
        "javascript:alert(1)",
    ] {
        let mut dish = new_dish(sides);
        dish["imageUrl"] = json!(url);
        let (status, _) = call(&app, "POST", "/api/v1/admin/menu", Some(&staff), Some(dish)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{url}");
    }

    let mut dish = new_dish(sides);
    dish["imageUrl"] =
        json!("https://upload.wikimedia.org/wikipedia/commons/e/ea/Kulfi_ice-cream.jpg");
    let (status, body) = call(&app, "POST", "/api/v1/admin/menu", Some(&staff), Some(dish)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test]
async fn duplicate_live_name_is_409(pool: PgPool) {
    let app = app(pool.clone());
    let staff = demo_staff(&app).await;
    let pizza = category_id(&pool, "Pizza").await;

    for name in ["Margherita", "margherita"] {
        let mut dish = new_dish(pizza);
        dish["name"] = json!(name);
        let (status, body) =
            call(&app, "POST", "/api/v1/admin/menu", Some(&staff), Some(dish)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{name}: {body}");
    }

    let farmhouse = common::item_id(&pool, "Farmhouse").await;
    let uri = format!("/api/v1/admin/menu/{farmhouse}");
    let (status, _) = call(
        &app,
        "PATCH",
        &uri,
        Some(&staff),
        Some(json!({ "name": "Margherita" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[sqlx::test]
async fn restore_seed_menu_undoes_staff_edits(pool: PgPool) {
    let app = app(pool.clone());
    let staff = demo_staff(&app).await;
    let sides = category_id(&pool, "Sides").await;
    let (_, seed_menu) = call(&app, "GET", "/api/v1/menu", None, None).await;

    let margherita = common::item_id(&pool, "Margherita").await;
    let farmhouse = common::item_id(&pool, "Farmhouse").await;
    let fries = common::item_id(&pool, "French Fries").await;
    let edits = [
        (
            margherita,
            json!({ "name": "Not Margherita", "pricePaise": 100 }),
        ),
        (farmhouse, json!({ "name": "Margherita", "soldOut": true })),
    ];
    for (id, patch) in edits {
        let uri = format!("/api/v1/admin/menu/{id}");
        let (status, body) = call(&app, "PATCH", &uri, Some(&staff), Some(patch)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (_, added) = call(
        &app,
        "POST",
        "/api/v1/admin/menu",
        Some(&staff),
        Some(new_dish(sides)),
    )
    .await;
    let uri = format!("/api/v1/admin/menu/{fries}");
    let (status, _) = call(&app, "DELETE", &uri, Some(&staff), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    restore_seed_menu(&pool).await.unwrap();

    let (_, restored) = call(&app, "GET", "/api/v1/menu", None, None).await;
    assert_eq!(restored, seed_menu, "every seed dish is back as shipped");
    let archived: bool =
        sqlx::query_scalar("SELECT archived_at IS NOT NULL FROM menu_items WHERE id = $1")
            .bind(added["id"].as_i64().unwrap() as i32)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(archived, "dishes staff added are archived, not deleted");
}

/// Waits until some session in this test's database is blocked on a lock.
async fn until_a_session_waits_on_a_lock(pool: &PgPool) {
    let blocked = async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), blocked)
        .await
        .expect("no session waited on a lock within 5 s");
}

#[sqlx::test]
async fn restore_seed_menu_waits_for_a_concurrent_insert(pool: PgPool) {
    let margherita = common::item_id(&pool, "Margherita").await;
    sqlx::query("UPDATE menu_items SET archived_at = now() WHERE id = $1")
        .bind(margherita)
        .execute(&pool)
        .await
        .unwrap();
    let mut insert = pool.begin().await.unwrap();
    let added: i32 = sqlx::query_scalar(
        "INSERT INTO menu_items
             (category_id, name, description, price_paise, image_url, ingredients, is_veg, sold_out)
         SELECT category_id, name, description, price_paise, image_url, ingredients, is_veg, sold_out
         FROM menu_items WHERE id = $1
         RETURNING id",
    )
    .bind(margherita)
    .fetch_one(&mut *insert)
    .await
    .unwrap();

    let reset = tokio::spawn({
        let pool = pool.clone();
        async move { restore_seed_menu(&pool).await }
    });
    until_a_session_waits_on_a_lock(&pool).await;
    insert.commit().await.unwrap();
    let result = reset.await.unwrap();

    assert!(
        result.is_ok(),
        "a staff dish named like a seed dish, inserted mid-reset, must not roll the reset back: {result:?}"
    );
    let live: Vec<i32> = sqlx::query_scalar(
        "SELECT id FROM menu_items WHERE lower(name) = 'margherita' AND archived_at IS NULL",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        live,
        vec![margherita],
        "the seed dish is live again and the staff copy {added} is archived"
    );
}
