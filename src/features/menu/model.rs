use serde::{Deserialize, Serialize};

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
