import os
import tomllib
from pathlib import Path

from pydantic import BaseModel, ConfigDict


class EmbeddingConfig(BaseModel):
    model_config = ConfigDict(frozen=True, strict=True, extra="forbid")

    base_url: str = "http://localhost:11434/v1"
    model: str = "nomic-embed-text"


class Config(BaseModel):
    model_config = ConfigDict(frozen=True, strict=True, extra="forbid")

    embeddings: EmbeddingConfig = EmbeddingConfig()


def load_config() -> Config:
    config_home = os.environ.get("XDG_CONFIG_HOME")
    base = Path(config_home) if config_home else Path.home() / ".config"
    path = base / "wl-semantic-clipboard" / "config.toml"

    if not path.exists():
        return Config()

    with path.open("rb") as file:
        return Config.model_validate(tomllib.load(file))
