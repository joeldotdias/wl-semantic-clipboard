ALTER TABLE entries ADD COLUMN hash BLOB;
CREATE INDEX entries_hash ON entries (hash);
