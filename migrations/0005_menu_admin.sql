-- Staff can now add, rename and archive dishes. A name only has to be unique
-- among live dishes, ignoring case, so an archived dish's name can be reused.
ALTER TABLE menu_items DROP CONSTRAINT menu_items_name_key;
CREATE UNIQUE INDEX menu_items_live_name_key
    ON menu_items (lower(name)) WHERE archived_at IS NULL;

-- The menu as shipped. One record is one seed dish, keyed by the menu item it
-- restores; the hourly reset copies these values back over staff edits.
CREATE TABLE menu_item_seeds (
    menu_item_id int PRIMARY KEY REFERENCES menu_items (id),
    category_id  int NOT NULL REFERENCES categories (id),
    name         text NOT NULL,
    description  text NOT NULL,
    price_paise  int NOT NULL CHECK (price_paise > 0),
    image_url    text NOT NULL,
    ingredients  text[] NOT NULL,
    is_veg       boolean NOT NULL,
    sold_out     boolean NOT NULL
);

INSERT INTO menu_item_seeds
    (menu_item_id, category_id, name, description, price_paise, image_url, ingredients, is_veg, sold_out)
SELECT id, category_id, name, description, price_paise, image_url, ingredients, is_veg, sold_out
FROM menu_items
WHERE archived_at IS NULL;
