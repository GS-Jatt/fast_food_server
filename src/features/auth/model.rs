use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::shared::error::{AppError, AppResult};

const NAME_MAX_CHARS: usize = 80;
const EMAIL_MAX_CHARS: usize = 254;
const PASSWORD_MIN_CHARS: usize = 8;
const PASSWORD_MAX_CHARS: usize = 128;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Customer,
    Staff,
}

#[derive(Debug)]
pub struct UnknownRole(String);

impl fmt::Display for UnknownRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown role {:?}", self.0)
    }
}

impl std::error::Error for UnknownRole {}

impl TryFrom<String> for Role {
    type Error = UnknownRole;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "customer" => Ok(Role::Customer),
            "staff" => Ok(Role::Staff),
            _ => Err(UnknownRole(value)),
        }
    }
}

#[derive(Serialize, sqlx::FromRow, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    #[sqlx(try_from = "String")]
    pub role: Role,
    /// A temporary account from the demo buttons, purged after a day.
    pub is_demo: bool,
}

#[derive(Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub user: UserDto,
}

#[derive(Deserialize)]
pub struct SignupRequest {
    pub name: String,
    pub email: String,
    pub password: String,
}

#[derive(Deserialize)]
pub struct DemoRequest {
    pub role: Role,
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// A signup that passed validation: trimmed name and email, password within
/// limits.
pub struct NewUser {
    pub name: String,
    pub email: String,
    pub password: String,
}

impl SignupRequest {
    pub fn validate(self) -> AppResult<NewUser> {
        let name = self.name.trim().to_owned();
        let email = self.email.trim().to_owned();
        let name_chars = name.chars().count();
        let password_chars = self.password.chars().count();

        if name_chars == 0 || name_chars > NAME_MAX_CHARS {
            return Err(AppError::BadRequest(format!(
                "name must be 1 to {NAME_MAX_CHARS} characters"
            )));
        }
        if !is_plausible_email(&email) {
            return Err(AppError::BadRequest(
                "enter a valid email address".to_owned(),
            ));
        }
        if !(PASSWORD_MIN_CHARS..=PASSWORD_MAX_CHARS).contains(&password_chars) {
            return Err(AppError::BadRequest(format!(
                "password must be {PASSWORD_MIN_CHARS} to {PASSWORD_MAX_CHARS} characters"
            )));
        }
        Ok(NewUser {
            name,
            email,
            password: self.password,
        })
    }
}

fn is_plausible_email(email: &str) -> bool {
    email.chars().count() <= EMAIL_MAX_CHARS
        && email
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
}
