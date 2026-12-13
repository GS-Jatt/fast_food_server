use sqlx::PgPool;

#[sqlx::test]
async fn legacy_tables_are_gone_and_new_ones_exist(pool: PgPool) {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables WHERE table_schema = 'public'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    for expected in [
        "users",
        "categories",
        "menu_items",
        "carts",
        "orders",
        "order_items",
        "favorites",
    ] {
        assert!(
            tables.iter().any(|t| t == expected),
            "missing table {expected}"
        );
    }
    for legacy in ["menus", "cart"] {
        assert!(
            !tables.iter().any(|t| t == legacy),
            "legacy table {legacy} still exists"
        );
    }
}
