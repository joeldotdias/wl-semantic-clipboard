import math
import sys

from semantic.config import load_config
from semantic.embed import embed
from semantic.history import db_path, load_text_entries


def cosine(a: list[float], b: list[float]) -> float:
    return math.sumprod(a, b) / (math.hypot(*a) * math.hypot(*b))


def main() -> None:
    query = " ".join(sys.argv[1:])
    if not query:
        sys.exit("usage: semantic <query>")

    config = load_config().embeddings
    entries = load_text_entries(db_path())[:200]
    texts = [entry.text[:2000] for entry in entries]

    vectors = embed(config, [f"search_document: {text}" for text in texts])
    [target] = embed(config, [f"search_query: {query}"])

    ranked = sorted(
        zip(texts, vectors, strict=True),
        key=lambda pair: cosine(target, pair[1]),
        reverse=True,
    )

    for text, vector in ranked[:5]:
        print(f"{cosine(target, vector):.3f} {' '.join(text.split())[:80]}")
