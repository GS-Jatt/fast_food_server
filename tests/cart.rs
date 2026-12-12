mod common;

use axum::http::StatusCode;
use common::{app, call, item_id, signup};
use serde_json::{Value, json};
use sqlx::PgPool;

fn line(menu_item_id: i32, quantity: i32) -> Value {
    json!({ "menuItemId": menu_item_id, "quantity": quantity })
}

#[sqlx::test]
async fn new_user_has_empty_cart(pool: PgPool) {
    let app = app(pool);
    let (token, _) = signup(&app, "empty@example.com").await;
    let (status, body) = call(&app, "GET", "/api/v1/cart", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "items": [], "totalPaise": 0 }));
}

#[sqlx::test]
async fn put_then_get_prices_from_menu(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let lassi = item_id(&pool, "Mango Lassi").await;
    let app = app(pool);
    let (token, _) = signup(&app, "prices@example.com").await;

    let (status, put_body) = call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(&token),
        Some(json!({ "items": [line(margherita, 2), line(lassi, 1)] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, body) = call(&app, "GET", "/api/v1/cart", Some(&token), None).await;
    assert_eq!(body, put_body);
    assert_eq!(body["totalPaise"], 2 * 24900 + 9900);
    let first = &body["items"][0];
    assert_eq!(first["menuItemId"], margherita);
    assert_eq!(first["name"], "Margherita");
    assert_eq!(first["unitPricePaise"], 24900);
    assert_eq!(first["quantity"], 2);
    assert_eq!(first["lineTotalPaise"], 49800);
    assert_eq!(first["soldOut"], false);
    assert!(first["imageUrl"].as_str().unwrap().starts_with("https://"));
    assert_eq!(body["items"][1]["menuItemId"], lassi);
}

#[sqlx::test]
async fn client_prices_are_ignored(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (token, _) = signup(&app, "cheat@example.com").await;
    let (status, body) = call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(&token),
        Some(
            json!({ "items": [{ "menuItemId": margherita, "quantity": 1, "unitPricePaise": 1 }] }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["totalPaise"], 24900);
}

#[sqlx::test]
async fn cart_requires_auth(pool: PgPool) {
    let app = app(pool);
    let (status, _) = call(&app, "GET", "/api/v1/cart", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(
        &app,
        "PUT",
        "/api/v1/cart",
        None,
        Some(json!({ "items": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn invalid_lines_are_rejected_and_cart_unchanged(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let archived = item_id(&pool, "Kulfi").await;
    sqlx::query("UPDATE menu_items SET archived_at = now() WHERE id = $1")
        .bind(archived)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool);
    let (token, _) = signup(&app, "invalid@example.com").await;
    let valid = json!({ "items": [line(margherita, 1)] });
    let (_, before) = call(&app, "PUT", "/api/v1/cart", Some(&token), Some(valid)).await;

    let bad_carts = [
        json!({ "items": [line(margherita, 0)] }),
        json!({ "items": [line(margherita, -1)] }),
        json!({ "items": [line(margherita, 21)] }),
        json!({ "items": [line(margherita, 1), line(margherita, 2)] }),
        json!({ "items": [line(999_999, 1)] }),
        json!({ "items": [line(archived, 1)] }),
        json!({ "items": (1..=31).map(|id| line(id, 1)).collect::<Vec<_>>() }),
    ];
    for bad in bad_carts {
        let (status, body) =
            call(&app, "PUT", "/api/v1/cart", Some(&token), Some(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
        assert!(body["error"].is_string(), "{bad}");
    }

    let (_, after) = call(&app, "GET", "/api/v1/cart", Some(&token), None).await;
    assert_eq!(after, before);
}

#[sqlx::test]
async fn empty_list_clears_cart(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (token, _) = signup(&app, "clear@example.com").await;
    call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(&token),
        Some(json!({ "items": [line(margherita, 1)] })),
    )
    .await;
    let (status, body) = call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(&token),
        Some(json!({ "items": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "items": [], "totalPaise": 0 }));
}

#[sqlx::test]
async fn sold_out_item_stays_in_cart_flagged(pool: PgPool) {
    let four_cheese = item_id(&pool, "Four Cheese").await;
    let app = app(pool);
    let (token, _) = signup(&app, "soldout@example.com").await;
    let (status, body) = call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(&token),
        Some(json!({ "items": [line(four_cheese, 1)] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"][0]["soldOut"], true);
}

#[sqlx::test]
async fn item_archived_after_adding_is_dropped(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool.clone());
    let (token, _) = signup(&app, "dropped@example.com").await;
    call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(&token),
        Some(json!({ "items": [line(margherita, 1)] })),
    )
    .await;
    sqlx::query("UPDATE menu_items SET archived_at = now() WHERE id = $1")
        .bind(margherita)
        .execute(&pool)
        .await
        .unwrap();
    let (_, body) = call(&app, "GET", "/api/v1/cart", Some(&token), None).await;
    assert_eq!(body, json!({ "items": [], "totalPaise": 0 }));
}

#[sqlx::test]
async fn carts_are_per_user(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (alice, _) = signup(&app, "alice@example.com").await;
    let (bob, _) = signup(&app, "bob@example.com").await;
    call(
        &app,
        "PUT",
        "/api/v1/cart",
        Some(&alice),
        Some(json!({ "items": [line(margherita, 3)] })),
    )
    .await;
    let (_, body) = call(&app, "GET", "/api/v1/cart", Some(&bob), None).await;
    assert_eq!(body["items"], json!([]));
}
