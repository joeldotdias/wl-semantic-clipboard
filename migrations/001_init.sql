CREATE TABLE entries (
    id         INTEGER PRIMARY KEY,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE mime_data (
    entry_id INTEGER NOT NULL REFERENCES entries (id) ON DELETE CASCADE,
    mime     TEXT NOT NULL,
    bytes    BLOB NOT NULL,
    PRIMARY KEY (entry_id, mime)
);
