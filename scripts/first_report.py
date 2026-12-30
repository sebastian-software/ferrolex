"""Paired first-place counts, including individual gains and losses."""

import json
import sys
from collections import Counter, defaultdict
from functools import lru_cache
from math import log2
from pathlib import Path

from catalog_report import table
from catalog_study import counts
from score_recovery import reorder


def support(word, left, right, freq, pairs):
    key = word.lower()
    return sum(
        log2(1 + n * 100 / (100 + freq[key]))
        for n in (pairs[left, key], pairs[key, right])
    )


def choose(locale, typo, words, old, raw, second, n, context):
    order = reorder(locale, typo, words, old, raw, n)
    if not order:
        return -1, -1
    # Retain the Portuguese override from the recovery pass.
    if old and order[0] != max(range(old), key=raw.__getitem__):
        return order[0], order[0]
    return order[0], max(
        order, key=lambda i: (raw[i] + second[i]) / 2 + 1.5 * context[i]
    )


def measure(root, tables):
    @lru_cache(1)
    def evidence(code):
        return counts(root, tables, code)

    contexts = {
        (key, word): (left, right)
        for key, word, left, right in map(
            json.loads, (root / "core/first-context.jsonl").open()
        )
    }
    stats = defaultdict(Counter)
    with (root / "core/first-models.jsonl").open() as stream:
        for line in stream:
            locale, kind, n, target, old, typo, words, raw, second = json.loads(line)
            source = (
                "github"
                if kind == "github"
                else locale
                if kind in {"learner", "merlin", "holdout"}
                else ""
            )
            left, right = contexts.get((source, typo), ("", ""))
            values = [0] * len(words)
            if left or right:
                f, p = evidence(locale[:2])
                values = [support(w, left, right, f, p) for w in words]
            before, after = choose(locale, typo, words, old, raw, second, n, values)
            _, alone = choose(
                locale, typo, words, old, raw, second, n, [0] * len(words)
            )
            a = target >= 0 and target == before
            b = target >= 0 and target == after
            order = reorder(locale, typo, words, old, raw, n)
            promoted = [after] + [i for i in order if i != after] if order else []
            row = stats[kind, locale]
            row.update(
                N=1,
                top3=int(target in promoted[:3]) - int(target in order[:3]),
                top10=int(target in promoted[:10]) - int(target in order[:10]),
                previous=int(a),
                isolated=int(0 <= target == alone),
                current=int(b),
                won=int(b and not a),
                lost=int(a and not b),
                recovered=int(b and target >= old and not a),
            )
    return stats


def validate(stats, lines):
    expected = {}
    for line in lines:
        fields = line.split()
        expected[fields[1], fields[0]] = (int(fields[2]), int(fields[11]))
    actual = {
        key: (r["N"], r["previous"]) for key, r in stats.items() if key[0] != "holdout"
    }
    if actual != expected:
        raise ValueError("Recovery baseline mismatch")
    for locale, size in (("de_DE", 376), ("en_US", 1491)):
        if stats["holdout", locale]["N"] != size:
            raise ValueError(f"{locale}: incomplete holdout")


def report(stats):
    print("# First-choice results\n")
    print(
        "See [method and limits](first-choice.md). Each score counts exact first hits. Recovered is the subset of wins from second-pass candidates."
    )
    for kind in (
        "holdout",
        "external",
        "learner",
        "merlin",
        "github",
        "office",
        "reserve",
        "rules",
        "cases",
        "devtest",
    ):
        groups = defaultdict(Counter)
        for (src, l), row in stats.items():
            if src == kind or (
                kind == "external"
                and src in ("learner", "merlin", "github", "office", "reserve", "rules")
            ):
                groups[l].update(row)
        if not groups:
            raise ValueError(f"No {kind} rows")
        print(f"\n## {kind}\n")
        total = sum(groups.values(), Counter())
        table(
            [
                "Locale",
                "N",
                "Previous",
                "Blend",
                "With neighbors",
                "Won",
                "Lost",
                "Recovered",
                "Δ top 3",
                "Δ top 10",
            ],
            (
                [
                    l,
                    *[
                        str(row[key])
                        for key in (
                            "N",
                            "previous",
                            "isolated",
                            "current",
                            "won",
                            "lost",
                            "recovered",
                            "top3",
                            "top10",
                        )
                    ],
                ]
                for l, row in [("Total", total), *sorted(groups.items())]
            ),
        )


if __name__ == "__main__":
    root = Path(sys.argv[1])
    stats = measure(root, Path(sys.argv[2]))
    previous = Path(sys.argv[3]) if len(sys.argv) > 3 else root / "core/recovered"
    validate(stats, previous.read_text().splitlines())
    report(stats)
