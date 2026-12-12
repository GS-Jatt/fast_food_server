mod common;

use std::time::Duration;

use axum::{
    Router,
    body::{Body, BodyDataStream},
    http::{Request, StatusCode, header},
};
use common::{app, call, item_id, place, signup};
use serde_json::json;
use sqlx::PgPool;
use tokio_stream::StreamExt;
use tower::ServiceExt;

/// How long a test waits for the next event before failing.
const FRAME_WAIT: Duration = Duration::from_secs(2);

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

/// Opens an event stream. `bearer` goes in the header; otherwise the token,
/// if any, is already in `uri`.
async fn open(
    app: &Router,
    uri: &str,
    bearer: Option<&str>,
) -> (StatusCode, Option<String>, BodyDataStream) {
    let mut req = Request::builder().uri(uri);
    if let Some(token) = bearer {
        req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let content_type = res
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_owned());
    (
        res.status(),
        content_type,
        res.into_body().into_data_stream(),
    )
}

/// The next complete SSE frame (up to the blank line that ends it).
async fn next_frame(stream: &mut BodyDataStream) -> String {
    let mut frame = String::new();
    while !frame.contains("\n\n") {
        let chunk = tokio::time::timeout(FRAME_WAIT, stream.next())
            .await
            .expect("no event within 2 s")
            .expect("stream ended")
            .unwrap();
        frame.push_str(std::str::from_utf8(&chunk).unwrap());
    }
    frame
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

#[sqlx::test]
async fn order_stream_needs_owner(pool: PgPool) {
    let app = app(pool.clone());
    let (owner, _) = signup(&app, "owner@example.com").await;
    let (other, _) = signup(&app, "other@example.com").await;
    let order = one_margherita(&app, &pool, &owner).await;
    let uri = format!("/api/v1/orders/{order}/events");

    let (status, _, _) = open(&app, &uri, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = open(&app, &format!("{uri}?token={other}"), None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "never a stream of someone else's order"
    );
    let (status, content_type, _) = open(&app, &format!("{uri}?token={owner}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("text/event-stream"));
}

#[sqlx::test]
async fn order_stream_gets_status_change(pool: PgPool) {
    let app = app(pool.clone());
    let customer = demo(&app, "customer").await;
    let staff = demo(&app, "staff").await;
    let order = one_margherita(&app, &pool, &customer).await;
    let (status, _, mut stream) = open(
        &app,
        &format!("/api/v1/orders/{order}/events?token={customer}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let uri = format!("/api/v1/admin/orders/{order}/status");
    let (status, _) = call(
        &app,
        "PATCH",
        &uri,
        Some(&staff),
        Some(json!({ "status": "accepted" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let frame = next_frame(&mut stream).await;
    assert!(frame.contains("event: status_changed"), "{frame}");
    assert!(frame.contains("\"accepted\""), "{frame}");
    assert!(frame.contains(&order), "{frame}");
}

#[sqlx::test]
async fn kitchen_stream_needs_staff(pool: PgPool) {
    let app = app(pool);
    let customer = demo(&app, "customer").await;

    let (status, _, _) = open(&app, "/api/v1/admin/events", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = open(
        &app,
        &format!("/api/v1/admin/events?token={customer}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn kitchen_stream_gets_new_orders(pool: PgPool) {
    let app = app(pool.clone());
    let staff = demo(&app, "staff").await;
    let (real_customer, _) = signup(&app, "real@example.com").await;
    let demo_customer = demo(&app, "customer").await;
    let (status, _, mut stream) =
        open(&app, &format!("/api/v1/admin/events?token={staff}"), None).await;
    assert_eq!(status, StatusCode::OK);

    let real_order = one_margherita(&app, &pool, &real_customer).await;
    let demo_order = one_margherita(&app, &pool, &demo_customer).await;

    let frame = next_frame(&mut stream).await;
    assert!(frame.contains("event: order_placed"), "{frame}");
    assert!(
        frame.contains(&demo_order),
        "demo staff hear about demo orders: {frame}"
    );
    assert!(
        !frame.contains(&real_order),
        "and never about a real customer's"
    );
    assert!(
        frame.contains("Asha Rao"),
        "the board can name who ordered: {frame}"
    );
}

#[sqlx::test]
async fn query_token_works_for_streams(pool: PgPool) {
    let app = app(pool.clone());
    let staff = demo(&app, "staff").await;

    let (status, _, _) = open(&app, "/api/v1/admin/events", Some(&staff)).await;
    assert_eq!(status, StatusCode::OK, "the header works too");
    let (status, _, _) = open(&app, &format!("/api/v1/admin/events?token={staff}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = open(&app, "/api/v1/admin/events?token=not-a-token", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = call(
        &app,
        "GET",
        &format!("/api/v1/admin/orders?token={staff}"),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "only streams take a token in the URL"
    );
}
