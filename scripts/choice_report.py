"""Evaluate challenger decisions without changing the recovery candidate pool."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from catalog_report import table
from catalog_study import counts, inverses
from catalog_vectors import fold
from first_report import choose, support
from score_recovery import reorder


def promote(typo, words, order, raw, second, challenger, context, previous, protected):
    if previous < 0 or protected:
        return previous
    winner = words[previous]
    if winner in dict(inverses(typo)) or fold(winner) == fold(typo):
        return previous

    def score(i):
        return 0.125 * (raw[i] + second[i]) + 0.75 * challenger[i] + 1.5 * context[i]

    best = max(order, key=score)
    return best if score(best) > score(previous) + 0.6 else previous


def measure(root, tables):
    contexts = {
        (key, word): (left, right)
        for key, word, left, right in map(
            json.loads, (root / "core/choice-context.jsonl").read_text().splitlines()
        )
    }
    stats = defaultdict(Counter)
    last = None
    with (
        (root / "core/choice-models.jsonl").open() as stream,
        (root / "core/first-models.jsonl").open() as old_stream,
    ):
        for line in stream:
            row = json.loads(line)
            locale, kind, n, target, old, typo, words, raw, second, challenger = row
            if kind != "fresh" and row[:-1] != json.loads(next(old_stream)):
                raise ValueError(f"{locale}: changed baseline scores")
            source = (
                "github"
                if kind in {"github", "fresh"}
                else locale
                if kind in {"learner", "merlin", "holdout"}
                else ""
            )
            left, right = contexts.get((source, typo), ("", ""))
            values = [0] * len(words)
            if left or right:
                if last != locale[:2]:
                    last = locale[:2]
                    freq, pairs = counts(root, tables, last)
                values = [support(w, left, right, freq, pairs) for w in words]
            base, before = choose(locale, typo, words, old, raw, second, n, values)
            order = reorder(locale, typo, words, old, raw, n)
            protected = old and base != max(range(old), key=raw.__getitem__)
            after = promote(
                typo, words, order, raw, second, challenger, values, before, protected
            )
            a = target >= 0 and target == before
            b = target >= 0 and target == after
            stats[kind, locale].update(
                N=1,
                previous=int(a),
                current=int(b),
                won=int(b and not a),
                lost=int(a and not b),
                changed=int(before != after),
            )
        if next(old_stream, None) is not None or stats["fresh", "en_US"]["N"] != 2000:
            raise ValueError("Incomplete paired evaluation")
    return stats


def report(stats, domain=False):
    methods = "domain-ranking" if domain else "choice-challenger"
    print("# Source-text results\n" if domain else "# First-place decisions\n")
    print(
        f"See [methods and limits]({methods}.md). Changed includes switches between two incorrect suggestions."
    )
    for kind in (
        *(["final", "pilot"] if domain else []),
        "fresh",
        "external",
        "holdout",
        "github",
        "learner",
        "merlin",
        "office",
        "reserve",
        "rules",
        "cases",
        "devtest",
    ):
        groups = defaultdict(Counter)
        for (src, locale), row in stats.items():
            if src == kind or (
                kind == "external"
                and src in ("github", "learner", "merlin", "office", "reserve", "rules")
            ):
                groups[locale].update(row)
        print(f"\n## {kind}\n")
        table(
            ["Locale", "N", "Previous", "New", "Won", "Lost", "Changed"],
            (
                [
                    name,
                    *[
                        str(r[key])
                        for key in (
                            "N",
                            "previous",
                            "current",
                            "won",
                            "lost",
                            "changed",
                        )
                    ],
                ]
                for name, r in [
                    ("Total", sum(groups.values(), Counter())),
                    *sorted(groups.items()),
                ]
            ),
        )


if __name__ == "__main__":
    report(measure(Path(sys.argv[1]), Path(sys.argv[2])))
