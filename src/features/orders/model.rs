use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    features::cart::model::{CartDto, CartEntry, MAX_LINES, MAX_QUANTITY},
    shared::error::{AppError, AppResult},
};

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

/// One line of a past order, and whether its dish can be ordered now.
#[derive(sqlx::FromRow)]
pub struct ReorderLine {
    pub menu_item_id: i32,
    pub name: String,
    pub quantity: i32,
    pub available: bool,
}

#[derive(Serialize)]
pub struct ReorderDto {
    pub cart: CartDto,
    /// How many of the order's lines reached the bill.
    pub added: usize,
    pub skipped: Vec<String>,
}

/// Adds a past order's lines to the bill's entries. Lines already on the bill
/// keep their place and gain the ordered quantity, capped at `MAX_QUANTITY`;
/// new lines go after them. Returns the names of lines left out: sold out,
/// archived, or past `MAX_LINES`.
pub fn merge_into_cart(
    mut entries: Vec<CartEntry>,
    ordered: &[ReorderLine],
) -> (Vec<CartEntry>, Vec<String>) {
    let mut skipped = Vec::new();
    for line in ordered {
        if !line.available {
            skipped.push(line.name.clone());
        } else if let Some(entry) = entries
            .iter_mut()
            .find(|entry| entry.menu_item_id == line.menu_item_id)
        {
            entry.quantity = (entry.quantity + line.quantity).min(MAX_QUANTITY);
        } else if entries.len() < MAX_LINES {
            entries.push(CartEntry {
                menu_item_id: line.menu_item_id,
                quantity: line.quantity.min(MAX_QUANTITY),
            });
        } else {
            skipped.push(line.name.clone());
        }
    }
    (entries, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(menu_item_id: i32, quantity: i32, available: bool) -> ReorderLine {
        ReorderLine {
            menu_item_id,
            name: format!("Dish {menu_item_id}"),
            quantity,
            available,
        }
    }

    #[test]
    fn merge_skips_lines_past_max_lines() {
        let full: Vec<CartEntry> = (1..=MAX_LINES as i32)
            .map(|id| CartEntry {
                menu_item_id: id,
                quantity: 1,
            })
            .collect();
        let ordered = [line(1, MAX_QUANTITY, true), line(999, 1, true)];

        let (entries, skipped) = merge_into_cart(full, &ordered);

        assert_eq!(entries.len(), MAX_LINES);
        assert_eq!(
            entries[0].quantity, MAX_QUANTITY,
            "existing line still merges"
        );
        assert_eq!(skipped, ["Dish 999"]);
    }

    #[test]
    fn merge_skips_unavailable_lines() {
        let (entries, skipped) = merge_into_cart(vec![], &[line(1, 2, false), line(2, 3, true)]);
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].menu_item_id, entries[0].quantity), (2, 3));
        assert_eq!(skipped, ["Dish 1"]);
    }
}
