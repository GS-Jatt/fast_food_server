use std::sync::Arc;

use fast_food_server::{
    app,
    features::auth::token::JwtKeys,
    shared::{config::Config, events::EventBus, jobs, state::AppState},
};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Config::from_env().unwrap_or_else(|err| panic!("invalid config: {err}"));

    let db = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .connect(&config.database_url)
        .await
        .expect("cannot connect to database");

    sqlx::migrate!()
        .run(&db)
        .await
        .expect("database migrations failed");

    jobs::spawn(db.clone());

    let jwt = JwtKeys::new(config.jwt_secret.as_bytes())
        .unwrap_or_else(|err| panic!("invalid JWT_SECRET: {err}"));
    let state = AppState {
        db,
        jwt: Arc::new(jwt),
        events: EventBus::new(),
    };
    let app = app::router(state, config.allowed_origins);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port))
        .await
        .expect("cannot bind port");
    tracing::info!("listening on {}", listener.local_addr().unwrap());
    axum::serve(listener, app).await.expect("server error");
}
