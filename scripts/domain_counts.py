"""Leave-document-out word and neighbor counts from the original text only."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from first_context import documents


def source(locale, kind):
    if kind in {"github", "fresh"}:
        return "github"
    return (
        locale
        if kind in {"merlin", "learner", "holdout", "inflection", "wiki", "external"}
        and locale in {"de_DE", "it_IT"}
        else ""
    )


def terms(sequences):
    for tokens in sequences:
        last = ""
        for token in tokens:
            key = token.lower() if token.isalpha() else ""
            if key:
                yield key
                if last:
                    yield last + " " + key
            last = key


def features(rows, contexts, docs):
    wanted = defaultdict(set)
    keys = {}
    for locale, kind, n, target, old, typo, words, *_ in rows:
        src = source(locale, kind)
        if not src:
            continue
        left, right = contexts.get((src, typo), ("", ""))
        words = [w.lower() for w in words]
        items = [(w, left + " " + w, w + " " + right) for w in words]
        keys[locale, kind, typo] = items
        for item in items:
            wanted[src, typo.lower()].update(item)
    totals = defaultdict(Counter)
    skipped = defaultdict(Counter)
    for src, sequences in docs:
        counts = Counter(terms(sequences))
        totals[src].update(counts)
        for token in counts:
            lookup = (src, token)
            if lookup in wanted:
                skipped[lookup].update(
                    {k: counts[k] for k in counts.keys() & wanted[lookup]}
                )
    for (locale, kind, typo), items in keys.items():
        src = source(locale, kind)
        yield [
            locale,
            kind,
            typo,
            [
                [totals[src][k] - skipped[src, typo.lower()][k] for k in item]
                for item in items
            ],
        ]


if __name__ == "__main__":
    root = Path(sys.argv[1])
    second = sys.argv[2:] == ["--second"]
    context_path = root / (
        "domain-test/context.jsonl" if second else "core/choice-context.jsonl"
    )
    model_path = root / (
        "domain-test/models.jsonl" if second else "core/choice-models.jsonl"
    )
    contexts = {
        (key, w): (l, r)
        for key, w, l, r in map(json.loads, context_path.read_text().splitlines())
    }
    with model_path.open() as stream:
        for row in features(map(json.loads, stream), contexts, documents(root)):
            print(json.dumps(row))
