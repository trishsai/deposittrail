-- The status an invoice or bill had before a confirmed match changed it, so that removing the
-- match puts back exactly what was imported. Owner: package C.
CREATE TABLE match_status_marks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    business_id INTEGER NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    record_kind TEXT NOT NULL,
    record_id INTEGER NOT NULL,
    original_status TEXT NOT NULL,
    UNIQUE (record_kind, record_id)
) STRICT;
