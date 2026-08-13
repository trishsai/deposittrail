-- Package W: indexes for the lookups that made loading and refreshing slow, and the owner's
-- decision that one bill is a copy of another.

CREATE TABLE bill_duplicate_marks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    bill_id INTEGER NOT NULL UNIQUE REFERENCES vendor_bills(id) ON DELETE CASCADE,
    duplicate_of INTEGER NOT NULL REFERENCES vendor_bills(id) ON DELETE CASCADE,
    note TEXT,
    marked_at TEXT NOT NULL,
    CHECK (bill_id <> duplicate_of)
) STRICT;
CREATE INDEX ix_bill_duplicate_marks_duplicate_of ON bill_duplicate_marks (duplicate_of);

-- Every Square item row looks its sale up by payment id (already indexed) or by order
-- reference.
CREATE INDEX ix_sales_business_id_order_ref ON sales (business_id, order_ref);

-- The linking step after each import reads two kinds of note kept beside raw rows.
CREATE INDEX ix_source_rows_w_txn ON source_rows (business_id)
    WHERE json_extract(raw_json, '$.txn') IS NOT NULL;
CREATE INDEX ix_source_rows_w_refund ON source_rows (business_id, json_extract(raw_json, '$.refund'))
    WHERE json_extract(raw_json, '$.refund') IS NOT NULL;
