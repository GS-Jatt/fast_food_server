-- The legacy tables were created by hand, held plain-text passwords and had no
-- migrations. The owner approved wiping them (2026-12-12), so they are dropped
-- rather than converted.
DROP TABLE IF EXISTS orders, cart, menus, users CASCADE;

CREATE EXTENSION IF NOT EXISTS citext;

CREATE TABLE users (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    email         citext NOT NULL UNIQUE CHECK (char_length(email) <= 254),
    password_hash text NOT NULL,
    role          text NOT NULL DEFAULT 'customer' CHECK (role IN ('customer', 'staff')),
    created_at    timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE categories (
    id         int GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       text NOT NULL UNIQUE,
    sort_order smallint NOT NULL
);

CREATE TABLE menu_items (
    id          int GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    category_id int NOT NULL REFERENCES categories (id),
    name        text NOT NULL UNIQUE,
    description text NOT NULL DEFAULT '',
    price_paise int NOT NULL CHECK (price_paise > 0),
    image_url   text NOT NULL,
    ingredients text[] NOT NULL DEFAULT '{}',
    is_veg      boolean NOT NULL,
    sold_out    boolean NOT NULL DEFAULT false,
    archived_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX menu_items_category_id_idx ON menu_items (category_id);

-- One cart per user. `items` holds only [{menuItemId, quantity}]; prices are
-- always read from menu_items so the browser can never set them.
CREATE TABLE carts (
    user_id    uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    items      jsonb NOT NULL DEFAULT '[]',
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE orders (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id       uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    status        text NOT NULL DEFAULT 'placed' CHECK (status IN (
                      'placed', 'accepted', 'preparing',
                      'out_for_delivery', 'delivered', 'cancelled')),
    total_paise   int NOT NULL CHECK (total_paise > 0),
    delivery_name text NOT NULL,
    phone         text NOT NULL,
    address       text NOT NULL,
    note          text NOT NULL DEFAULT '',
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX orders_user_id_created_at_idx ON orders (user_id, created_at DESC);
CREATE INDEX orders_status_created_at_idx ON orders (status, created_at);

-- Name and price are captured at order time so order history survives menu
-- edits.
CREATE TABLE order_items (
    order_id         uuid NOT NULL REFERENCES orders (id) ON DELETE CASCADE,
    menu_item_id     int NOT NULL REFERENCES menu_items (id),
    name             text NOT NULL,
    unit_price_paise int NOT NULL CHECK (unit_price_paise > 0),
    quantity         int NOT NULL CHECK (quantity BETWEEN 1 AND 20),
    PRIMARY KEY (order_id, menu_item_id)
);
CREATE INDEX order_items_menu_item_id_idx ON order_items (menu_item_id);

CREATE TABLE favorites (
    user_id      uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    menu_item_id int NOT NULL REFERENCES menu_items (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, menu_item_id)
);
CREATE INDEX favorites_menu_item_id_idx ON favorites (menu_item_id);
