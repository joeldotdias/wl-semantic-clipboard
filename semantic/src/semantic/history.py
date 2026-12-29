import os
import sqlite3
from contextlib import closing
from pathlib import Path

from pydantic import BaseModel, ConfigDict

QUERY = """
    SELECT e.hash, d.bytes AS content
    FROM entries e
    JOIN mime_data d ON d.entry_id = e.id
    WHERE e.hash IS NOT NULL
      AND d.mime IN ('text/plain;charset=utf-8', 'UTF8_STRING', 'text/plain')
    ORDER BY e.id DESC
"""


class TextEntry(BaseModel):
    model_config = ConfigDict(frozen=True, strict=True)

    hash: bytes
    content: bytes

    @property
    def text(self) -> str:
        return self.content.decode(errors="replace")


def db_path() -> Path:
    data_home = os.environ.get("XDG_DATA_HOME")
    base = Path(data_home) if data_home else Path.home() / ".local" / "share"
    return base / "wl-semantic-clipboard" / "history.db"


def load_text_entries(path: Path) -> list[TextEntry]:
    uri = f"{path.as_uri()}?mode=ro"

    with closing(sqlite3.connect(uri, uri=True)) as conn:
        conn.row_factory = sqlite3.Row
        return [TextEntry.model_validate(dict(row)) for row in conn.execute(QUERY)]
