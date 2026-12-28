use std::fs;

use anyhow::{Context, Result};
use rusqlite::{Connection, params};

use crate::transfer::MimeData;

const MIGRATIONS: [&str; 2] = [
    include_str!("../migrations/001_init.sql"),
    include_str!("../migrations/002_dedupe.sql"),
];

pub struct Store {
    // great now i'll be confused between this and wayland client connection
    conn: Connection,
}

pub struct EntrySummary {
    pub id: i64,
    pub mime: String,
    /// the first 400 bytes only for text preview
    pub text_prefix: Option<Vec<u8>>,
    pub len: i64,
}

impl Store {
    pub fn open() -> Result<Self> {
        let dir = dirs::data_dir()
            .context("no data directory")?
            .join("wl-semantic-clipboard");

        fs::create_dir_all(&dir)?;

        let conn = Connection::open(dir.join("history.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;

        let version: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (idx, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let next = idx + 1;
            conn.execute_batch(&format!(
                "BEGIN; {sql} PRAGMA user_version = {next}; COMMIT;"
            ))?;
        }

        Ok(Self { conn })
    }

    pub fn save(&mut self, entry: &[MimeData]) -> Result<()> {
        let Some(main) = entry.first() else {
            return Ok(());
        };
        let txn = self.conn.transaction()?;

        let hash = blake3::hash(&main.bytes);
        // let hash = hash.as_bytes().as_slice();

        txn.execute("DELETE FROM entries WHERE hash = ?1", [hash.as_bytes()])?;
        txn.execute("INSERT INTO entries (hash) VALUES (?1)", [hash.as_bytes()])?;

        let entry_id = txn.last_insert_rowid();

        for data in entry {
            txn.execute(
                "INSERT INTO mime_data (entry_id, mime, bytes) VALUES (?1, ?2, ?3)",
                params![entry_id, data.mime, data.bytes],
            )?;
        }

        txn.commit()?;
        Ok(())
    }

    pub fn list(&self, limit: u32) -> Result<Vec<EntrySummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id,
                d.mime,
                CASE WHEN d.mime LIKE 'text/%' OR d.mime = 'UTF8_STRING'
                     THEN substr(d.bytes, 1, 400)
                END,
                length(d.bytes)
         FROM entries e
         JOIN mime_data d ON d.rowid = (
             SELECT rowid FROM mime_data
             WHERE entry_id = e.id
             ORDER BY CASE
                 WHEN mime IN ('text/plain;charset=utf-8', 'UTF8_STRING', 'text/plain') THEN 0
                 WHEN mime = 'text/uri-list' THEN 1
                 WHEN mime LIKE 'image/%' THEN 2
                 ELSE 3
             END
             LIMIT 1
         )
         ORDER BY e.id DESC
         LIMIT ?1",
        )?;

        let summaries = stmt
            .query_map([limit], |row| {
                Ok(EntrySummary {
                    id: row.get(0)?,
                    mime: row.get(1)?,
                    text_prefix: row.get(2)?,
                    len: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(summaries)
    }

    pub fn load(&self, id: i64) -> Result<Vec<MimeData>> {
        let mut stmt = self
            .conn
            .prepare("SELECT mime, bytes FROM mime_data WHERE entry_id = ?1")?;

        let entry = stmt
            .query_map([id], |row| {
                Ok(MimeData {
                    mime: row.get(0)?,
                    bytes: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(entry)
    }
}
