use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::shared::error::{AppError, AppResult};

pub const MAX_QUANTITY: i32 = 20;
pub const MAX_LINES: usize = 30;

/// What the cart stores: an item and how many. Never a price.
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CartEntry {
    pub menu_item_id: i32,
    pub quantity: i32,
}

#[derive(Deserialize)]
pub struct CartUpdate {
    pub items: Vec<CartEntry>,
}

impl CartUpdate {
    /// Checks line count, quantities and duplicates. Whether each item exists
    /// is checked against the database by the caller.
    pub fn validate(self) -> AppResult<Vec<CartEntry>> {
        if self.items.len() > MAX_LINES {
            return Err(AppError::BadRequest(format!(
                "a cart can hold at most {MAX_LINES} different items"
            )));
        }
        let mut seen = HashSet::new();
        for entry in &self.items {
            if !(1..=MAX_QUANTITY).contains(&entry.quantity) {
                return Err(AppError::BadRequest(format!(
                    "quantity must be between 1 and {MAX_QUANTITY}"
                )));
            }
            if !seen.insert(entry.menu_item_id) {
                return Err(AppError::BadRequest(format!(
                    "menu item {} appears more than once",
                    entry.menu_item_id
                )));
            }
        }
        Ok(self.items)
    }
}

/// One cart line joined with the live menu row.
#[derive(sqlx::FromRow)]
pub struct CartLine {
    pub menu_item_id: i32,
    pub name: String,
    pub image_url: String,
    pub unit_price_paise: i32,
    pub quantity: i32,
    pub sold_out: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CartLineDto {
    pub menu_item_id: i32,
    pub name: String,
    pub image_url: String,
    pub unit_price_paise: i32,
    pub quantity: i32,
    pub line_total_paise: i64,
    pub sold_out: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CartDto {
    pub items: Vec<CartLineDto>,
    pub total_paise: i64,
}

impl From<Vec<CartLine>> for CartDto {
    fn from(lines: Vec<CartLine>) -> Self {
        let items: Vec<CartLineDto> = lines
            .into_iter()
            .map(|line| CartLineDto {
                line_total_paise: i64::from(line.unit_price_paise) * i64::from(line.quantity),
                menu_item_id: line.menu_item_id,
                name: line.name,
                image_url: line.image_url,
                unit_price_paise: line.unit_price_paise,
                quantity: line.quantity,
                sold_out: line.sold_out,
            })
            .collect();
        let total_paise = items.iter().map(|item| item.line_total_paise).sum();
        CartDto { items, total_paise }
    }
}
