use std::env;

use axum::http::HeaderValue;

const DEFAULT_PORT: u16 = 8080;
const DEFAULT_DB_MAX_CONNECTIONS: u32 = 10;

pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub allowed_origins: Vec<HeaderValue>,
    pub port: u16,
    pub db_max_connections: u32,
}

impl Config {
    /// Reads and validates every setting at startup so a bad deploy fails on
    /// boot instead of on the first request.
    pub fn from_env() -> Result<Config, String> {
        Ok(Config {
            database_url: required("DATABASE_URL")?,
            jwt_secret: required("JWT_SECRET")?,
            allowed_origins: parse_origins(&env::var("ALLOWED_ORIGINS").unwrap_or_default())?,
            port: parsed_or("PORT", DEFAULT_PORT)?,
            db_max_connections: parsed_or("DB_MAX_CONNECTIONS", DEFAULT_DB_MAX_CONNECTIONS)?,
        })
    }
}

fn required(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("{name} must be set"))
}

fn parsed_or<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match env::var(name) {
        Ok(raw) => raw
            .parse()
            .map_err(|_| format!("{name} is not valid: {raw}")),
        Err(_) => Ok(default),
    }
}

fn parse_origins(raw: &str) -> Result<Vec<HeaderValue>, String> {
    raw.split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(|origin| {
            origin
                .parse()
                .map_err(|_| format!("ALLOWED_ORIGINS has an invalid origin: {origin}"))
        })
        .collect()
}
