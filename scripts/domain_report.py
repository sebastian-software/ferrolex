"""Evaluate the fixed source-text rule against the frozen challenger."""

import json
import sys
from collections import Counter, defaultdict
from math import log2
from pathlib import Path

from catalog_study import counts
from choice_report import choose, promote, reorder, report, support
from domain_counts import source


def bonus(info, frequency, cap):
    count, left, right = info
    prior = log2(1 + count)
    if cap:
        prior = min(prior, 2 + log2(1 + frequency))
    return 0.4 * prior + 2 * sum(
        log2(1 + n * 100 / (100 + count)) for n in (left, right)
    )


def decide(order, previous, raw, second, challenger, context, evidence, neighbors=None):
    if previous < 0 or not any(evidence):
        return previous

    def score(i):
        return (
            0.25 * (raw[i] + second[i])
            + 0.5 * challenger[i]
            + 1.5 * context[i]
            + evidence[i]
        )

    best = max(order, key=score)
    if neighbors is not None and neighbors[best] <= neighbors[previous]:
        return previous
    if evidence[best] <= evidence[previous] or score(best) <= score(previous) + 1:
        return previous
    return best


def measure(root, tables, second=False, mixed=False):
    folder = root / ("domain-test" if second else "core")
    context_path = folder / ("context.jsonl" if second else "choice-context.jsonl")
    count_path = folder / ("counts.jsonl" if second else "domain.jsonl")
    model_path = folder / ("models.jsonl" if second else "choice-models.jsonl")
    contexts = {
        (key, w): (l, r)
        for key, w, l, r in map(json.loads, context_path.read_text().splitlines())
    }
    evidence = {
        (l, k, w): v
        for l, k, w, v in map(json.loads, count_path.read_text().splitlines())
    }
    final = set((folder / "final.txt").read_text().splitlines()) if second else set()
    stats = defaultdict(Counter)
    last = None
    with model_path.open() as stream:
        for line in stream:
            locale, kind, n, target, old, typo, words, raw, other, challenger = (
                json.loads(line)
            )
            src = source(locale, kind)
            context = [0] * len(words)
            extra = [0] * len(words)
            neighbors = None
            if src:
                if last != locale[:2]:
                    last = locale[:2]
                    freq, pairs = counts(root, tables, last)
                left, right = contexts.get((src, typo), ("", ""))
                context = [support(w, left, right, freq, pairs) for w in words]
                info = evidence[locale, kind, typo]
                if len(info) != len(words):
                    raise ValueError("Mismatched candidate counts")
                if src == "github" and last == "en":
                    neighbors = [l + r for _, l, r in info]
                extra = [
                    bonus(item, freq[w.lower()], src == "github" and last != "en")
                    for item, w in zip(info, words)
                ]
            base, prior = choose(locale, typo, words, old, raw, other, n, context)
            order = reorder(locale, typo, words, old, raw, n)
            protected = old and base != max(range(old), key=raw.__getitem__)
            before = promote(
                typo, words, order, raw, other, challenger, context, prior, protected
            )
            after = (
                before
                if protected or (src == "github" and not mixed)
                else decide(
                    order, before, raw, other, challenger, context, extra, neighbors
                )
            )
            a = target >= 0 and target == before
            b = target >= 0 and target == after
            stats[
                ("final" if typo in final else "pilot") if second else kind, locale
            ].update(
                N=1,
                previous=int(a),
                current=int(b),
                won=int(b and not a),
                lost=int(a and not b),
                changed=int(before != after),
            )
    return stats


if __name__ == "__main__":
    root, tables = map(Path, sys.argv[1:3])
    mixed = sys.argv[3:] == ["--mixed"]
    stats = measure(root, tables, mixed=mixed)
    stats.update(measure(root, tables, True, mixed=mixed))
    for kind, size in (
        ("pilot", 2000),
        ("final", len((root / "domain-test/final.txt").read_text().splitlines())),
    ):
        if stats[kind, "en_US"]["N"] != size:
            raise ValueError("Incomplete English evaluation")
    report(stats, domain=True)
