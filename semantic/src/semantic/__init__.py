from semantic.history import db_path, load_text_entries


def main() -> None:
    for entry in load_text_entries(db_path())[:10]:
        print(entry.hash.hex()[:8], " ".join(entry.text.split())[:80])
