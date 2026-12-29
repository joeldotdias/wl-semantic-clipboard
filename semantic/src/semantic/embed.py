import httpx
from pydantic import BaseModel

from semantic.config import EmbeddingConfig


class Embedding(BaseModel):
    index: int
    embedding: list[float]


class EmbeddingResponse(BaseModel):
    data: list[Embedding]


def embed(config: EmbeddingConfig, texts: list[str]) -> list[list[float]]:
    res = httpx.post(
        f"{config.base_url}/embeddings",
        json={"model": config.model, "input": texts},
        timeout=120,
    )

    res.raise_for_status()
    body = EmbeddingResponse.model_validate_json(res.content)

    return [item.embedding for item in sorted(body.data, key=lambda item: item.index)]
