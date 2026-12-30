import os
import sqlite3
from pathlib import Path

import sqlite_vec
from pydantic import BaseModel, ConfigDict

SCHEMA = """
    CREATE TABLE IF NOT EXISTS embeddings (
        hash   BLOB NOT NULL,
        model  TEXT NOT NULL,
        vector BLOB NOT NULL,
        PRIMARY KEY (hash, model)
    )
"""

TEXT_MIMES = "('text/plain;charset=utf-8', 'UTF8_STRING', 'text/plain')"

PENDING = f"""
    SELECT e.hash, d.bytes AS content
    FROM history.entries e
    JOIN history.mime_data d ON d.entry_id = e.id
    WHERE d.mime IN {TEXT_MIMES}
      AND e.hash IS NOT NULL
      AND NOT EXISTS (
          SELECT 1 FROM embeddings v WHERE v.hash = e.hash AND v.model = ?
      )
"""

SEARCH = f"""
    SELECT e.id, d.bytes AS content,
           vec_distance_cosine(v.vector, ?) AS distance
    FROM embeddings v
    JOIN history.entries e ON e.hash = v.hash
    JOIN history.mime_data d ON d.entry_id = e.id
    WHERE v.model = ? AND d.mime IN {TEXT_MIMES}
    ORDER BY distance
    LIMIT ?
"""


class Row(BaseModel):
    model_config = ConfigDict(frozen=True, strict=True)

    content: bytes

    @property
    def text(self) -> str:
        return self.content.decode(errors="replace")


class Pending(Row):
    hash: bytes


class Match(Row):
    id: int
    distance: float


def data_dir() -> Path:
    data_home = os.environ.get("XDG_DATA_HOME")
    base = Path(data_home) if data_home else Path.home() / ".local" / "share"
    return base / "wl-semantic-clipboard"


def connect(directory: Path) -> sqlite3.Connection:
    conn = sqlite3.connect((directory / "embeddings.db").as_uri(), uri=True)
    conn.row_factory = sqlite3.Row

    conn.enable_load_extension(True)
    sqlite_vec.load(conn)
    conn.enable_load_extension(False)

    history = f"{(directory / 'history.db').as_uri()}?mode=ro"
    conn.execute("ATTACH DATABASE ? AS history", (history,))
    conn.execute(SCHEMA)
    return conn


def pending(conn: sqlite3.Connection, model: str) -> list[Pending]:
    return [
        Pending.model_validate(dict(row)) for row in conn.execute(PENDING, (model,))
    ]


def save(
    conn: sqlite3.Connection,
    model: str,
    entries: list[Pending],
    vectors: list[list[float]],
) -> None:
    rows = [
        (entry.hash, model, sqlite_vec.serialize_float32(vector))
        for entry, vector in zip(entries, vectors, strict=True)
    ]

    with conn:
        conn.executemany("INSERT OR REPLACE INTO embeddings VALUES (?, ?, ?)", rows)


def search(
    conn: sqlite3.Connection, model: str, target: list[float], limit: int = 5
) -> list[Match]:
    params = (sqlite_vec.serialize_float32(target), model, limit)

    return [Match.model_validate(dict(row)) for row in conn.execute(SEARCH, params)]
