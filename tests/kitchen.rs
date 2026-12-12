mod common;

use axum::{Router, http::StatusCode};
use common::{app, call, item_id, place, signup};
use serde_json::{Value, json};
use sqlx::PgPool;

/// A demo account's token for `role` ("customer" or "staff").
async fn demo(app: &Router, role: &str) -> String {
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/auth/demo",
        None,
        Some(json!({ "role": role })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["token"].as_str().unwrap().to_owned()
}

/// A real (non-demo) staff member: signed up, then promoted in the database.
async fn real_staff(app: &Router, pool: &PgPool, email: &str) -> String {
    let (token, _) = signup(app, email).await;
    sqlx::query("UPDATE users SET role = 'staff' WHERE email = $1")
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
    token
}

async fn one_margherita(app: &Router, pool: &PgPool, token: &str) -> String {
    let margherita = item_id(pool, "Margherita").await;
    place(
        app,
        token,
        json!([{ "menuItemId": margherita, "quantity": 1 }]),
    )
    .await
}

async fn set_status(app: &Router, token: &str, id: &str, status: &str) -> (StatusCode, Value) {
    let uri = format!("/api/v1/admin/orders/{id}/status");
    call(
        app,
        "PATCH",
        &uri,
        Some(token),
        Some(json!({ "status": status })),
    )
    .await
}

async fn board_ids(app: &Router, token: &str) -> Vec<String> {
    let (status, body) = call(app, "GET", "/api/v1/admin/orders", Some(token), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body.as_array()
        .unwrap()
        .iter()
        .map(|order| order["id"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test]
async fn kitchen_routes_need_staff(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let order = one_margherita(&app, &pool, &customer).await;

    let (status, _) = call(&app, "GET", "/api/v1/admin/orders", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = call(&app, "GET", "/api/v1/admin/orders", Some(&customer), None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"], "forbidden");
    let (status, _) = set_status(&app, &customer, &order, "accepted").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn status_moves_one_step_forward(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let staff = demo(&app, "staff").await;
    let order = one_margherita(&app, &pool, &customer).await;

    for next in ["accepted", "preparing", "out_for_delivery", "delivered"] {
        let (status, body) = set_status(&app, &staff, &order, next).await;
        assert_eq!(status, StatusCode::OK, "{next}: {body}");
        assert_eq!(body["status"], next);
        assert_eq!(body["id"], order.as_str());
        assert_eq!(body["items"][0]["name"], "Margherita");
    }
    let uri = format!("/api/v1/orders/{order}");
    let (_, seen) = call(&app, "GET", &uri, Some(&customer), None).await;
    assert_eq!(seen["status"], "delivered", "the customer sees the change");
}

#[sqlx::test]
async fn skipping_or_going_back_is_409(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let staff = demo(&app, "staff").await;
    let order = one_margherita(&app, &pool, &customer).await;

    let (status, body) = set_status(&app, &staff, &order, "preparing").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, _) = set_status(&app, &staff, &order, "accepted").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = set_status(&app, &staff, &order, "placed").await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = set_status(&app, &staff, &order, "accepted").await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "repeating a step is not a move"
    );

    let (status, body) = set_status(&app, &staff, &order, "eaten").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].is_string());
}

#[sqlx::test]
async fn cancel_allowed_until_out_for_delivery(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let staff = demo(&app, "staff").await;

    for steps in [&[][..], &["accepted"], &["accepted", "preparing"]] {
        let order = one_margherita(&app, &pool, &customer).await;
        for step in steps {
            set_status(&app, &staff, &order, step).await;
        }
        let (status, body) = set_status(&app, &staff, &order, "cancelled").await;
        assert_eq!(status, StatusCode::OK, "after {steps:?}: {body}");
        assert_eq!(body["status"], "cancelled");
    }

    let order = one_margherita(&app, &pool, &customer).await;
    for step in ["accepted", "preparing", "out_for_delivery"] {
        set_status(&app, &staff, &order, step).await;
    }
    let (status, _) = set_status(&app, &staff, &order, "cancelled").await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "out for delivery can't be cancelled"
    );
}

#[sqlx::test]
async fn concurrent_accepts_one_wins(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let first = demo(&app, "staff").await;
    let second = demo(&app, "staff").await;
    let order = one_margherita(&app, &pool, &customer).await;

    let (a, b) = tokio::join!(
        set_status(&app, &first, &order, "accepted"),
        set_status(&app, &second, &order, "accepted"),
    );
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);

    let status: String = sqlx::query_scalar("SELECT status FROM orders WHERE id = $1::uuid")
        .bind(&order)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "accepted", "moved exactly one step");
}

#[sqlx::test]
async fn demo_staff_see_only_demo_orders(pool: PgPool) {
    let app = app(pool.clone());
    let (real_customer, _) = signup(&app, "real@example.com").await;
    let demo_customer = demo(&app, "customer").await;
    let staff = demo(&app, "staff").await;
    let real_order = one_margherita(&app, &pool, &real_customer).await;
    let demo_order = one_margherita(&app, &pool, &demo_customer).await;

    let ids = board_ids(&app, &staff).await;
    assert!(ids.contains(&demo_order));
    assert!(
        !ids.contains(&real_order),
        "a real customer's details never reach demo staff"
    );

    let uri = format!("/api/v1/orders/{real_order}");
    let (status, _) = call(&app, "GET", &uri, Some(&staff), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = set_status(&app, &staff, &real_order, "accepted").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn real_staff_see_all_orders(pool: PgPool) {
    let app = app(pool.clone());
    let (real_customer, _) = signup(&app, "real@example.com").await;
    let demo_customer = demo(&app, "customer").await;
    let staff = real_staff(&app, &pool, "chef@example.com").await;
    let real_order = one_margherita(&app, &pool, &real_customer).await;
    let demo_order = one_margherita(&app, &pool, &demo_customer).await;

    let ids = board_ids(&app, &staff).await;
    assert_eq!(
        ids,
        [real_order, demo_order],
        "waiting orders, oldest first"
    );
}

#[sqlx::test]
async fn staff_can_read_any_order(pool: PgPool) {
    let app = app(pool.clone());
    let (real_customer, _) = signup(&app, "real@example.com").await;
    let demo_customer = demo(&app, "customer").await;
    let demo_staff = demo(&app, "staff").await;
    let staff = real_staff(&app, &pool, "chef@example.com").await;
    let real_order = one_margherita(&app, &pool, &real_customer).await;
    let demo_order = one_margherita(&app, &pool, &demo_customer).await;

    for (token, order) in [
        (&staff, &real_order),
        (&staff, &demo_order),
        (&demo_staff, &demo_order),
    ] {
        let uri = format!("/api/v1/orders/{order}");
        let (status, body) = call(&app, "GET", &uri, Some(token), None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["deliveryName"], "Asha Rao");
    }
}

#[sqlx::test]
async fn finished_orders_leave_the_board_after_a_day(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let staff = demo(&app, "staff").await;
    let old_delivered = one_margherita(&app, &pool, &customer).await;
    let old_placed = one_margherita(&app, &pool, &customer).await;
    let fresh_delivered = one_margherita(&app, &pool, &customer).await;
    sqlx::query(
        "UPDATE orders SET status = 'delivered', updated_at = now() - interval '25 hours'
         WHERE id = $1::uuid",
    )
    .bind(&old_delivered)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE orders SET updated_at = now() - interval '25 hours' WHERE id = $1::uuid")
        .bind(&old_placed)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE orders SET status = 'delivered' WHERE id = $1::uuid")
        .bind(&fresh_delivered)
        .execute(&pool)
        .await
        .unwrap();

    let ids = board_ids(&app, &staff).await;
    assert!(
        !ids.contains(&old_delivered),
        "finished a day ago: off the board"
    );
    assert!(
        ids.contains(&old_placed),
        "still waiting: stays however old"
    );
    assert!(
        ids.contains(&fresh_delivered),
        "finished today: still shown"
    );
}

#[sqlx::test]
async fn waiting_orders_stay_on_a_full_board(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let staff = demo(&app, "staff").await;
    let waiting = one_margherita(&app, &pool, &customer).await;
    sqlx::query("UPDATE orders SET created_at = now() - interval '1 hour' WHERE id = $1::uuid")
        .bind(&waiting)
        .execute(&pool)
        .await
        .unwrap();
    // 200 newer orders finished today: enough to fill the board's cap.
    sqlx::query(
        "INSERT INTO orders (user_id, status, total_paise, delivery_name, phone, address)
         SELECT user_id, 'delivered', total_paise, delivery_name, phone, address
         FROM orders, generate_series(1, 200)
         WHERE id = $1::uuid",
    )
    .bind(&waiting)
    .execute(&pool)
    .await
    .unwrap();

    let ids = board_ids(&app, &staff).await;
    assert!(
        ids.contains(&waiting),
        "an order still waiting is never pushed off by finished ones"
    );
}
