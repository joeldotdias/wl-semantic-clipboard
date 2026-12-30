import math
import sys
from contextlib import closing
from itertools import batched

from semantic import store
from semantic.config import load_config
from semantic.embed import embed


def cosine(a: list[float], b: list[float]) -> float:
    return math.sumprod(a, b) / (math.hypot(*a) * math.hypot(*b))


def main() -> None:
    query = " ".join(sys.argv[1:])
    if not query:
        sys.exit("usage: semantic <query>")

    config = load_config().embeddings

    with closing(store.connect(store.data_dir())) as conn:
        for batch in batched(store.pending(conn, config.model), 32, strict=False):
            texts = [f"search_document: {entry.text[:2000]}" for entry in batch]
            store.save(conn, config.model, list(batch), embed(config, texts))

        [target] = embed(config, [f"search_query: {query}"])
        for match in store.search(conn, config.model, target):
            preview = " ".join(match.text.split())[:80]
            print(f"{match.id}\t{1 - match.distance:.3f} {preview}")
