use std::env;

use axum::http::HeaderValue;

const DEFAULT_PORT: u16 = 8080;
const DEFAULT_DB_MAX_CONNECTIONS: u32 = 10;
const MIN_JWT_SECRET_BYTES: usize = 32;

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
            jwt_secret: jwt_secret()?,
            allowed_origins: parse_origins(&required("ALLOWED_ORIGINS")?)?,
            port: parsed_or("PORT", DEFAULT_PORT)?,
            db_max_connections: parsed_or("DB_MAX_CONNECTIONS", DEFAULT_DB_MAX_CONNECTIONS)?,
        })
    }
}

fn required(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("{name} must be set"))
}

fn jwt_secret() -> Result<String, String> {
    let secret = required("JWT_SECRET")?;
    validate_jwt_secret(&secret)?;
    Ok(secret)
}

fn validate_jwt_secret(secret: &str) -> Result<(), String> {
    if secret.len() < MIN_JWT_SECRET_BYTES {
        return Err(format!(
            "JWT_SECRET must be at least {MIN_JWT_SECRET_BYTES} bytes"
        ));
    }
    Ok(())
}

fn parsed_or<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match env::var(name) {
        Ok(raw) => raw
            .parse()
            .map_err(|_| format!("{name} is not valid: {raw}")),
        Err(_) => Ok(default),
    }
}

/// Exact browser origins (`scheme://host[:port]`, no path or trailing slash),
/// comma-separated. An empty list would silently block every browser.
fn parse_origins(raw: &str) -> Result<Vec<HeaderValue>, String> {
    let origins: Vec<&str> = raw
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .collect();
    if origins.is_empty() {
        return Err("ALLOWED_ORIGINS must list at least one origin".to_owned());
    }
    origins
        .into_iter()
        .map(|origin| {
            let host = origin
                .strip_prefix("https://")
                .or_else(|| origin.strip_prefix("http://"));
            match host {
                Some(host) if !host.is_empty() && !host.contains('/') => origin
                    .parse()
                    .map_err(|_| format!("ALLOWED_ORIGINS has an invalid origin: {origin}")),
                _ => Err(format!(
                    "ALLOWED_ORIGINS entries must look like https://host[:port] \
                     with no path or trailing slash: {origin}"
                )),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{parse_origins, validate_jwt_secret};

    /// Copying `.env.example` without editing it must not start a server with
    /// a secret that is public in the repo.
    #[test]
    fn env_example_secret_is_rejected() {
        let example = include_str!("../../.env.example");
        let secret = example
            .lines()
            .find_map(|line| line.strip_prefix("JWT_SECRET="))
            .expect(".env.example lists JWT_SECRET");
        assert!(
            validate_jwt_secret(secret).is_err(),
            "{secret:?} would be accepted"
        );
    }

    #[test]
    fn origins_parse_a_comma_list() {
        let origins =
            parse_origins("https://fast-order.vercel.app, http://localhost:5173").unwrap();
        assert_eq!(origins.len(), 2);
        assert_eq!(origins[1], "http://localhost:5173");
    }

    #[test]
    fn origins_reject_values_a_browser_never_sends() {
        for bad in [
            "",
            " , ",
            "https://fast-order.vercel.app/",
            "https://fast-order.vercel.app/app",
            "fast-order.vercel.app",
            "*",
        ] {
            assert!(parse_origins(bad).is_err(), "{bad:?} should be rejected");
        }
    }
}
