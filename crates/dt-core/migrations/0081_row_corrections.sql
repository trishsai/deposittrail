-- What the owner decided about a row an import rejected or held. The row's own cells are
-- never changed; corrected values live here.
CREATE TABLE row_corrections (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    source_row_id INTEGER NOT NULL REFERENCES source_rows(id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK (action IN ('accept','skip','fix')),
    cells_json TEXT CHECK (cells_json IS NULL OR json_valid(cells_json)),
    previous_outcome TEXT NOT NULL,
    previous_reason_code TEXT,
    previous_reason TEXT,
    previous_hash TEXT NOT NULL,
    previous_raw_json TEXT NOT NULL,
    actor TEXT NOT NULL DEFAULT 'owner',
    created_at TEXT NOT NULL,
    undone_at TEXT
) STRICT;
CREATE INDEX ix_row_corrections_source_row_id ON row_corrections (source_row_id);
CREATE INDEX ix_row_corrections_business_id_id ON row_corrections (business_id, id);
