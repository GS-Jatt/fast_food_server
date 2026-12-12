use chrono::{Duration, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::model::Role;
use crate::shared::error::{AppError, AppResult};

const TOKEN_LIFETIME_HOURS: i64 = 24;

#[derive(Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub role: Role,
    pub exp: usize,
}

pub struct JwtKeys {
    encoding: EncodingKey,
    decoding: DecodingKey,
}

impl JwtKeys {
    pub fn new(secret: &[u8]) -> Result<JwtKeys, String> {
        Ok(JwtKeys {
            encoding: EncodingKey::from_secret(secret).map_err(|err| err.to_string())?,
            decoding: DecodingKey::from_secret(secret).map_err(|err| err.to_string())?,
        })
    }

    pub fn issue(&self, user_id: Uuid, role: Role) -> AppResult<String> {
        let exp = (Utc::now() + Duration::hours(TOKEN_LIFETIME_HOURS)).timestamp() as usize;
        let claims = Claims {
            sub: user_id,
            role,
            exp,
        };
        encode(&Header::new(Algorithm::HS256), &claims, &self.encoding)
            .map_err(|err| AppError::Internal(format!("token signing failed: {err}")))
    }

    /// Any invalid, tampered or expired token is `Unauthorized`.
    pub fn verify(&self, token: &str) -> AppResult<Claims> {
        decode::<Claims>(token, &self.decoding, &Validation::new(Algorithm::HS256))
            .map(|data| data.claims)
            .map_err(|_| AppError::Unauthorized)
    }
}
