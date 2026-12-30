"""Replay the earlier catalog's filtered external pairs with fixed FLORES settings."""

import sys
from collections import Counter
from pathlib import Path

from catalog_study import additions, counts, expansion, features, metrics, order
from learn_errors import edits


def evaluate(root, prior, tables, locale):
    base = root / "bench39"
    settings = list(
        map(float, (root / "score" / locale).read_text().splitlines()[0].split()[16:20])
    )
    dev = (base / f"{locale}.dev.out").read_text().splitlines()
    errors = Counter(
        change
        for line in dev
        for typo, word in [line.split("\t")[:2]]
        for change in edits(word, typo)
    )
    groups = {}
    for kind in ("office", "rules", "reserve"):
        path = prior / f"{locale}.{kind}.out"
        if path.exists():
            rows = [line.split("\t") for line in path.read_text().splitlines()]
            if rows:
                groups[kind] = [[r[1], r[2], "", "", "", *r[3::3]] for r in rows]
    if not groups:
        return
    freq, pairs = counts(root, tables, locale[:2])
    accepted, candidates = expansion(
        root, locale, freq, {r[0] for rows in groups.values() for r in rows}
    )
    for kind, rows in groups.items():
        ranked = []
        for row in rows:
            extra = additions(row, candidates, accepted, freq)
            ranked.append(
                (row[1], order(features(row, extra, freq, pairs, errors), settings))
            )
        print(
            locale,
            kind,
            len(rows),
            *metrics((r[1], r[5:]) for r in rows),
            *metrics(ranked),
        )


if __name__ == "__main__":
    evaluate(*(Path(arg) for arg in sys.argv[1:4]), sys.argv[4])
