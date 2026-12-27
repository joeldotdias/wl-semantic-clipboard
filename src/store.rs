use std::fs;

use anyhow::{Context, Result};
use rusqlite::{Connection, params};

use crate::transfer::MimeData;

pub struct Store {
    // great now i'll be confused between this and wayland client connection
    conn: Connection,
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
        if version == 0 {
            conn.execute_batch(concat!(
                "BEGIN;",
                include_str!("../migrations/001_init.sql"),
                "PRAGMA user_version = 1;",
                "COMMIT;",
            ))?;
        }

        Ok(Self { conn })
    }

    pub fn save(&mut self, entry: &[MimeData]) -> Result<()> {
        let txn = self.conn.transaction()?;
        txn.execute("INSERT INTO entries DEFAULT VALUES", [])?;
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
}
