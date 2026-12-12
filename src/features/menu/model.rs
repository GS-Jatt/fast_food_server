use serde::{Deserialize, Serialize};

use crate::shared::error::{AppError, AppResult};

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CategoryDto {
    pub id: i32,
    pub name: String,
    pub sort_order: i16,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct MenuItemDto {
    pub id: i32,
    pub category_id: i32,
    pub name: String,
    pub description: String,
    pub price_paise: i32,
    pub image_url: String,
    pub ingredients: Vec<String>,
    pub is_veg: bool,
    pub sold_out: bool,
}

#[derive(Deserialize)]
pub struct MenuQuery {
    pub category: Option<i32>,
    pub q: Option<String>,
}

const NAME_MAX_CHARS: usize = 80;
const DESCRIPTION_MAX_CHARS: usize = 300;
const PRICE_MAX_PAISE: i32 = 1_000_000;
const INGREDIENTS_MAX: usize = 12;
const INGREDIENT_MAX_CHARS: usize = 40;
const IMAGE_URL_MAX_CHARS: usize = 500;
/// Photo hosts the seed menu uses (see migrations/0002_seed_menu.sql). Staff
/// edits are public, so photos may only come from these.
const IMAGE_HOSTS: [&str; 2] = ["images.unsplash.com", "upload.wikimedia.org"];

/// A staff edit to a dish. On create, `categoryId`, `name`, `pricePaise`,
/// `imageUrl` and `isVeg` are required; on edit every field is optional and
/// absent fields stay as they are.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MenuItemFields {
    pub category_id: Option<i32>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub price_paise: Option<i32>,
    pub image_url: Option<String>,
    pub ingredients: Option<Vec<String>>,
    pub is_veg: Option<bool>,
    pub sold_out: Option<bool>,
}

/// A complete, validated new dish.
pub struct NewMenuItem {
    pub category_id: i32,
    pub name: String,
    pub description: String,
    pub price_paise: i32,
    pub image_url: String,
    pub ingredients: Vec<String>,
    pub is_veg: bool,
    pub sold_out: bool,
}

impl MenuItemFields {
    /// Checks and trims every field that is present.
    pub fn validate(mut self) -> AppResult<Self> {
        if let Some(name) = &mut self.name {
            *name = name.trim().to_owned();
            if !(1..=NAME_MAX_CHARS).contains(&name.chars().count()) {
                return Err(bad(format!(
                    "name must be 1 to {NAME_MAX_CHARS} characters"
                )));
            }
        }
        if let Some(description) = &mut self.description {
            *description = description.trim().to_owned();
            if description.chars().count() > DESCRIPTION_MAX_CHARS {
                return Err(bad(format!(
                    "description must be at most {DESCRIPTION_MAX_CHARS} characters"
                )));
            }
        }
        if let Some(price) = self.price_paise
            && !(1..=PRICE_MAX_PAISE).contains(&price)
        {
            return Err(bad(format!(
                "price must be between 1 and {PRICE_MAX_PAISE} paise"
            )));
        }
        if let Some(url) = &mut self.image_url {
            *url = url.trim().to_owned();
            if url.chars().count() > IMAGE_URL_MAX_CHARS || !is_allowed_image(url) {
                return Err(bad(format!(
                    "photo must be an https link on {}",
                    IMAGE_HOSTS.join(" or ")
                )));
            }
        }
        if let Some(ingredients) = &mut self.ingredients {
            for ingredient in ingredients.iter_mut() {
                *ingredient = ingredient.trim().to_owned();
            }
            if ingredients.len() > INGREDIENTS_MAX
                || ingredients
                    .iter()
                    .any(|i| !(1..=INGREDIENT_MAX_CHARS).contains(&i.chars().count()))
            {
                return Err(bad(format!(
                    "at most {INGREDIENTS_MAX} ingredients, each 1 to {INGREDIENT_MAX_CHARS} characters"
                )));
            }
        }
        Ok(self)
    }

    /// Validates a create request, requiring the fields a dish can't do without.
    pub fn into_new(self) -> AppResult<NewMenuItem> {
        let fields = self.validate()?;
        let missing = |field: &str| bad(format!("{field} is required"));
        Ok(NewMenuItem {
            category_id: fields.category_id.ok_or_else(|| missing("categoryId"))?,
            name: fields.name.ok_or_else(|| missing("name"))?,
            description: fields.description.unwrap_or_default(),
            price_paise: fields.price_paise.ok_or_else(|| missing("pricePaise"))?,
            image_url: fields.image_url.ok_or_else(|| missing("imageUrl"))?,
            ingredients: fields.ingredients.unwrap_or_default(),
            is_veg: fields.is_veg.ok_or_else(|| missing("isVeg"))?,
            sold_out: fields.sold_out.unwrap_or(false),
        })
    }
}

fn bad(message: String) -> AppError {
    AppError::BadRequest(message)
}

/// `https://` on one of `IMAGE_HOSTS`, with no user info or port that could
/// point the host elsewhere.
fn is_allowed_image(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !url.chars().any(char::is_whitespace) && IMAGE_HOSTS.contains(&host)
}

#[cfg(test)]
mod tests {
    use super::is_allowed_image;

    #[test]
    fn image_hosts_are_matched_exactly() {
        assert!(is_allowed_image(
            "https://images.unsplash.com/photo.jpg?w=800"
        ));
        assert!(is_allowed_image("https://upload.wikimedia.org/a/b.jpg"));
        assert!(!is_allowed_image(
            "https://images.unsplash.com:8443/photo.jpg"
        ));
        assert!(!is_allowed_image(
            "https://images.unsplash.com@evil.example.com/"
        ));
        assert!(!is_allowed_image(
            "https://images.unsplash.com.evil.example.com/"
        ));
        assert!(!is_allowed_image("http://images.unsplash.com/photo.jpg"));
    }
}
