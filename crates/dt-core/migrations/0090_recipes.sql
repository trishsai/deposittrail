-- What goes into each item sold, as the owner's recipe file states it. The quantity is for one
-- sold item, in millionths of `unit`, the ingredient's base unit when the row was imported.
CREATE TABLE recipe_lines (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    item_product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    ingredient_product_id INTEGER NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    quantity_micro INTEGER NOT NULL CHECK (quantity_micro > 0),
    unit TEXT NOT NULL,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    UNIQUE (business_id, item_product_id, ingredient_product_id)
) STRICT;
CREATE INDEX ix_recipe_lines_ingredient_product_id ON recipe_lines (ingredient_product_id);
CREATE INDEX ix_recipe_lines_item_product_id ON recipe_lines (item_product_id);
CREATE INDEX ix_recipe_lines_source_row_id ON recipe_lines (source_row_id);
