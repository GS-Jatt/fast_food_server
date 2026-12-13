-- Keep each order line where it sat on the bill, so the order page lists items
-- in the same order the customer added them.
ALTER TABLE order_items ADD COLUMN line_number smallint;

-- Orders placed before this were shown sorted by name; keep that for them.
UPDATE order_items AS oi
SET line_number = numbered.line_number
FROM (
    SELECT order_id, menu_item_id,
           row_number() OVER (PARTITION BY order_id ORDER BY name) AS line_number
    FROM order_items
) AS numbered
WHERE oi.order_id = numbered.order_id AND oi.menu_item_id = numbered.menu_item_id;

ALTER TABLE order_items
    ALTER COLUMN line_number SET NOT NULL,
    ADD CONSTRAINT order_items_line_number_positive CHECK (line_number >= 1),
    ADD CONSTRAINT order_items_order_id_line_number_key UNIQUE (order_id, line_number);
