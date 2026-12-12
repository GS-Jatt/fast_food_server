use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::shared::error::{AppError, AppResult};

const NAME_MAX_CHARS: usize = 80;
const PHONE_MIN_DIGITS: usize = 7;
const PHONE_MAX_DIGITS: usize = 15;
const ADDRESS_MIN_CHARS: usize = 5;
const ADDRESS_MAX_CHARS: usize = 300;
const NOTE_MAX_CHARS: usize = 300;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceOrderRequest {
    pub delivery_name: String,
    pub phone: String,
    pub address: String,
    pub note: Option<String>,
}

/// Delivery details that passed validation, trimmed.
pub struct DeliveryDetails {
    pub name: String,
    pub phone: String,
    pub address: String,
    pub note: String,
}

impl PlaceOrderRequest {
    pub fn validate(self) -> AppResult<DeliveryDetails> {
        let name = self.delivery_name.trim().to_owned();
        let phone = self.phone.trim().to_owned();
        let address = self.address.trim().to_owned();
        let note = self.note.unwrap_or_default().trim().to_owned();

        if !(1..=NAME_MAX_CHARS).contains(&name.chars().count()) {
            return Err(bad(format!(
                "name must be 1 to {NAME_MAX_CHARS} characters"
            )));
        }
        if !is_valid_phone(&phone) {
            return Err(bad(format!(
                "phone must have {PHONE_MIN_DIGITS} to {PHONE_MAX_DIGITS} digits"
            )));
        }
        if !(ADDRESS_MIN_CHARS..=ADDRESS_MAX_CHARS).contains(&address.chars().count()) {
            return Err(bad(format!(
                "address must be {ADDRESS_MIN_CHARS} to {ADDRESS_MAX_CHARS} characters"
            )));
        }
        if note.chars().count() > NOTE_MAX_CHARS {
            return Err(bad(format!(
                "note must be at most {NOTE_MAX_CHARS} characters"
            )));
        }
        Ok(DeliveryDetails {
            name,
            phone,
            address,
            note,
        })
    }
}

fn bad(message: String) -> AppError {
    AppError::BadRequest(message)
}

/// Digits only, after removing spaces, dashes and one leading `+`.
fn is_valid_phone(phone: &str) -> bool {
    let digits: String = phone
        .strip_prefix('+')
        .unwrap_or(phone)
        .chars()
        .filter(|c| *c != ' ' && *c != '-')
        .collect();
    digits.chars().all(|c| c.is_ascii_digit())
        && (PHONE_MIN_DIGITS..=PHONE_MAX_DIGITS).contains(&digits.len())
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OrderSummaryDto {
    pub id: Uuid,
    pub status: String,
    pub total_paise: i32,
    pub item_count: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OrderItemDto {
    pub menu_item_id: i32,
    pub name: String,
    pub unit_price_paise: i32,
    pub quantity: i32,
    pub line_total_paise: i32,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct OrderDto {
    pub id: Uuid,
    pub status: String,
    pub total_paise: i32,
    pub created_at: DateTime<Utc>,
    pub delivery_name: String,
    pub phone: String,
    pub address: String,
    pub note: String,
    #[sqlx(skip)]
    pub items: Vec<OrderItemDto>,
}
