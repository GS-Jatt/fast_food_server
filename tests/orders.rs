mod common;

use axum::http::StatusCode;
use common::{app, call, item_id, signup};
use serde_json::{Value, json};
use sqlx::PgPool;

fn delivery() -> Value {
    json!({
        "deliveryName": "Asha Rao",
        "phone": "+91 98765-43210",
        "address": "12 MG Road, Bengaluru",
        "note": "Ring twice"
    })
}

async fn fill_cart(app: &axum::Router, token: &str, items: Value) {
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

#[sqlx::test]
async fn place_order_uses_server_prices_and_clears_cart(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let lassi = item_id(&pool, "Mango Lassi").await;
    let app = app(pool);
    let (token, _) = signup(&app, "order@example.com").await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 2 }, { "menuItemId": lassi, "quantity": 1 }]),
    )
    .await;

    let (status, order) = call(
        &app,
        "POST",
        "/api/v1/orders",
        Some(&token),
        Some(delivery()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert!(order["id"].is_string());
    assert_eq!(order["status"], "placed");
    assert_eq!(order["totalPaise"], 2 * 24900 + 9900);
    assert_eq!(order["deliveryName"], "Asha Rao");
    assert_eq!(order["phone"], "+91 98765-43210");
    assert_eq!(order["note"], "Ring twice");
    assert!(order["createdAt"].as_str().unwrap().contains('T'));
    let items = order["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let names: Vec<&str> = items.iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["Margherita", "Mango Lassi"],
        "items keep the order they had on the bill"
    );
    assert_eq!(items[0]["quantity"], 2);
    assert_eq!(items[0]["lineTotalPaise"], 49800);

    let (_, cart) = call(&app, "GET", "/api/v1/cart", Some(&token), None).await;
    assert_eq!(cart["items"], json!([]));
}

#[sqlx::test]
async fn note_is_optional(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (token, _) = signup(&app, "nonote@example.com").await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await;
    let mut body = delivery();
    body.as_object_mut().unwrap().remove("note");
    let (status, order) = call(&app, "POST", "/api/v1/orders", Some(&token), Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    assert_eq!(order["note"], "");
}

#[sqlx::test]
async fn orders_require_auth(pool: PgPool) {
    let app = app(pool);
    let (status, _) = call(&app, "POST", "/api/v1/orders", None, Some(delivery())).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = call(&app, "GET", "/api/v1/orders", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn empty_cart_is_400(pool: PgPool) {
    let app = app(pool);
    let (token, _) = signup(&app, "emptycart@example.com").await;
    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/orders",
        Some(&token),
        Some(delivery()),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "cart is empty");
}

#[sqlx::test]
async fn sold_out_item_is_409_and_cart_kept(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool.clone());
    let (token, _) = signup(&app, "late@example.com").await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await;
    sqlx::query("UPDATE menu_items SET sold_out = true WHERE id = $1")
        .bind(margherita)
        .execute(&pool)
        .await
        .unwrap();

    let (status, body) = call(
        &app,
        "POST",
        "/api/v1/orders",
        Some(&token),
        Some(delivery()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"], "Margherita is sold out");
    let (_, cart) = call(&app, "GET", "/api/v1/cart", Some(&token), None).await;
    assert_eq!(cart["items"].as_array().unwrap().len(), 1);
    let orders: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(orders, 0);
}

#[sqlx::test]
async fn invalid_delivery_fields_are_400(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (token, _) = signup(&app, "fields@example.com").await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await;

    let cases = [
        ("phone", json!("12ab")),
        ("phone", json!("123456")),
        ("phone", json!("1234567890123456")),
        ("address", json!("x")),
        ("address", json!("a".repeat(301))),
        ("deliveryName", json!("  ")),
        ("note", json!("n".repeat(301))),
    ];
    for (field, value) in cases {
        let mut body = delivery();
        body[field] = value.clone();
        let (status, response) =
            call(&app, "POST", "/api/v1/orders", Some(&token), Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field} = {value}");
        assert!(response["error"].is_string());
    }
}

#[sqlx::test]
async fn other_users_order_is_404(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (alice, _) = signup(&app, "alice@example.com").await;
    let (bob, _) = signup(&app, "bob@example.com").await;
    fill_cart(
        &app,
        &alice,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await;
    let (_, order) = call(
        &app,
        "POST",
        "/api/v1/orders",
        Some(&alice),
        Some(delivery()),
    )
    .await;
    let uri = format!("/api/v1/orders/{}", order["id"].as_str().unwrap());

    let (status, _) = call(&app, "GET", &uri, Some(&bob), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, mine) = call(&app, "GET", &uri, Some(&alice), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mine, order);
    let (_, bobs) = call(&app, "GET", "/api/v1/orders", Some(&bob), None).await;
    assert_eq!(bobs, json!([]));
}

#[sqlx::test]
async fn unknown_or_malformed_order_id_is_404_or_400(pool: PgPool) {
    let app = app(pool);
    let (token, _) = signup(&app, "ids@example.com").await;
    let (status, _) = call(
        &app,
        "GET",
        "/api/v1/orders/00000000-0000-0000-0000-000000000000",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&app, "GET", "/api/v1/orders/not-a-uuid", Some(&token), None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn orders_listed_newest_first(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let lassi = item_id(&pool, "Mango Lassi").await;
    let app = app(pool);
    let (token, _) = signup(&app, "list@example.com").await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await;
    let (_, first) = call(
        &app,
        "POST",
        "/api/v1/orders",
        Some(&token),
        Some(delivery()),
    )
    .await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": lassi, "quantity": 3 }]),
    )
    .await;
    let (_, second) = call(
        &app,
        "POST",
        "/api/v1/orders",
        Some(&token),
        Some(delivery()),
    )
    .await;

    let (status, list) = call(&app, "GET", "/api/v1/orders", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["id"], second["id"]);
    assert_eq!(list[0]["itemCount"], 3);
    assert_eq!(list[0]["totalPaise"], 3 * 9900);
    assert_eq!(list[0]["status"], "placed");
    assert!(list[0]["createdAt"].is_string());
    assert_eq!(list[1]["id"], first["id"]);
}

/// The race window is small, so the double submit is repeated; without the
/// cart lock at least one round creates two orders.
#[sqlx::test]
async fn concurrent_double_submit_creates_one_order(pool: PgPool) {
    const ROUNDS: i64 = 20;
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool.clone());
    let (token, _) = signup(&app, "double@example.com").await;

    for round in 0..ROUNDS {
        fill_cart(
            &app,
            &token,
            json!([{ "menuItemId": margherita, "quantity": 1 }]),
        )
        .await;
        let (a, b) = tokio::join!(
            call(
                &app,
                "POST",
                "/api/v1/orders",
                Some(&token),
                Some(delivery())
            ),
            call(
                &app,
                "POST",
                "/api/v1/orders",
                Some(&token),
                Some(delivery())
            ),
        );
        let mut statuses = [a.0, b.0];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::CREATED, StatusCode::BAD_REQUEST],
            "round {round}"
        );
    }
    let orders: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(orders, ROUNDS);
}

#[sqlx::test]
async fn price_change_after_order_keeps_history(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool.clone());
    let (token, _) = signup(&app, "history@example.com").await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await;
    let (_, order) = call(
        &app,
        "POST",
        "/api/v1/orders",
        Some(&token),
        Some(delivery()),
    )
    .await;
    sqlx::query("UPDATE menu_items SET price_paise = 99900, name = 'Renamed' WHERE id = $1")
        .bind(margherita)
        .execute(&pool)
        .await
        .unwrap();

    let uri = format!("/api/v1/orders/{}", order["id"].as_str().unwrap());
    let (_, detail) = call(&app, "GET", &uri, Some(&token), None).await;
    assert_eq!(detail["items"][0]["unitPricePaise"], 24900);
    assert_eq!(detail["items"][0]["name"], "Margherita");
    assert_eq!(detail["totalPaise"], 24900);
}

/// Fills the bill with `items`, places the order and returns its id.
async fn place(app: &axum::Router, token: &str, items: Value) -> String {
    fill_cart(app, token, items).await;
    let (status, order) = call(app, "POST", "/api/v1/orders", Some(token), Some(delivery())).await;
    assert_eq!(status, StatusCode::CREATED, "{order}");
    order["id"].as_str().unwrap().to_owned()
}

async fn reorder(app: &axum::Router, token: &str, order_id: &str) -> (StatusCode, Value) {
    let uri = format!("/api/v1/orders/{order_id}/reorder");
    call(app, "POST", &uri, Some(token), None).await
}

fn quantities(cart: &Value) -> Vec<(String, i64)> {
    cart["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["name"].as_str().unwrap().to_owned(),
                i["quantity"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[sqlx::test]
async fn reorder_fills_cart_from_order(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let lassi = item_id(&pool, "Mango Lassi").await;
    let app = app(pool);
    let (token, _) = signup(&app, "again@example.com").await;
    let order_id = place(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 2 }, { "menuItemId": lassi, "quantity": 1 }]),
    )
    .await;

    let (status, body) = reorder(&app, &token, &order_id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        quantities(&body["cart"]),
        [("Margherita".to_owned(), 2), ("Mango Lassi".to_owned(), 1)]
    );
    assert_eq!(body["cart"]["totalPaise"], 2 * 24900 + 9900);
    assert_eq!(body["skipped"], json!([]));
    assert_eq!(body["added"], 2);

    let (_, cart) = call(&app, "GET", "/api/v1/cart", Some(&token), None).await;
    assert_eq!(cart, body["cart"], "the bill is saved, not just returned");
}

#[sqlx::test]
async fn reorder_merges_and_caps_quantity(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let lassi = item_id(&pool, "Mango Lassi").await;
    let app = app(pool);
    let (token, _) = signup(&app, "merge@example.com").await;
    let order_id = place(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 10 }, { "menuItemId": lassi, "quantity": 1 }]),
    )
    .await;
    fill_cart(
        &app,
        &token,
        json!([{ "menuItemId": margherita, "quantity": 15 }]),
    )
    .await;

    let (status, body) = reorder(&app, &token, &order_id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        quantities(&body["cart"]),
        [("Margherita".to_owned(), 20), ("Mango Lassi".to_owned(), 1)],
        "existing lines stay first; 15 + 10 is capped at 20"
    );
}

#[sqlx::test]
async fn reorder_skips_sold_out_and_archived_items(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let lassi = item_id(&pool, "Mango Lassi").await;
    let farmhouse = item_id(&pool, "Farmhouse").await;
    let app = app(pool.clone());
    let (token, _) = signup(&app, "skip@example.com").await;
    let order_id = place(
        &app,
        &token,
        json!([
            { "menuItemId": margherita, "quantity": 1 },
            { "menuItemId": lassi, "quantity": 1 },
            { "menuItemId": farmhouse, "quantity": 1 }
        ]),
    )
    .await;
    sqlx::query("UPDATE menu_items SET sold_out = true WHERE id = $1")
        .bind(lassi)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE menu_items SET archived_at = now() WHERE id = $1")
        .bind(farmhouse)
        .execute(&pool)
        .await
        .unwrap();

    let (status, body) = reorder(&app, &token, &order_id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(quantities(&body["cart"]), [("Margherita".to_owned(), 1)]);
    assert_eq!(body["skipped"], json!(["Mango Lassi", "Farmhouse"]));
    assert_eq!(
        body["added"], 1,
        "lets the web say when nothing could be added"
    );
}

#[sqlx::test]
async fn reorder_other_users_order_is_404(pool: PgPool) {
    let margherita = item_id(&pool, "Margherita").await;
    let app = app(pool);
    let (owner, _) = signup(&app, "owner@example.com").await;
    let (other, _) = signup(&app, "other@example.com").await;
    let order_id = place(
        &app,
        &owner,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await;

    let (status, _) = reorder(&app, &other, &order_id).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, cart) = call(&app, "GET", "/api/v1/cart", Some(&other), None).await;
    assert_eq!(
        cart["items"],
        json!([]),
        "nothing leaks into the caller's bill"
    );

    let (status, _) = reorder(&app, &owner, "00000000-0000-0000-0000-000000000000").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
