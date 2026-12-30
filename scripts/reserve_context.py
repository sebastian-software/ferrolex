"""Prepare unlabeled, source-isolated original documents and dictionary checks."""

import json
import sys
from collections import defaultdict
from pathlib import Path

from catalog_study import accepted_words, counts
from external_reserve import records, verify
from wiki_inputs import LANG


def build(root, tables):
    verify(root)
    folder = root / "reserve-run"
    texts = defaultdict(set)
    for source, locale, words, _ in records(root):
        if words:
            texts[source, locale].add(tuple(words))
    for locale in LANG.values():
        freq, _ = counts(root, tables, locale[:2])
        vocab = set(freq)
        for (src, lang), docs in texts.items():
            if lang != locale:
                continue
            with (folder / f"{src}-{lang}.jsonl").open("w") as stream:
                for doc in sorted(docs):
                    vocab.update(w.lower() for w in doc if w.isalpha())
                    print(json.dumps(doc, ensure_ascii=False), file=stream)
        vocab = {w for w in vocab if w.isalpha() and 2 <= len(w) <= 24}
        vocab.update(w.capitalize() for w in list(vocab))
        valid = accepted_words(root, locale, sorted(vocab))
        (folder / f"{locale}.valid").write_text(
            "".join(w + "\n" for w in sorted(valid))
        )


if __name__ == "__main__":
    build(*map(Path, sys.argv[1:3]))
