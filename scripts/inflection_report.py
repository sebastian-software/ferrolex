"""Measure fixed source weights on spelling and unseen inflection errors."""

import json
import sys
from collections import Counter, defaultdict
from functools import partial
from math import log2
from pathlib import Path

from catalog_report import table
from catalog_study import counts
from choice_report import choose, promote, reorder, support
from domain_counts import features, source
from domain_report import bonus, decide
from first_context import collect, learner_documents


def samples(root, grid=False):
    for path in (root / "core/choice-models.jsonl", root / "inflection/models.jsonl"):
        if grid and path.name == "models.jsonl":
            continue
        with path.open() as stream:
            for row in map(json.loads, stream):
                if source(*row[:2]) in ("de_DE", "it_IT"):
                    yield row


def evidence(root, rows, documents=learner_documents):
    wanted = defaultdict(set)
    found = defaultdict(lambda: defaultdict(set))
    for locale, _, _, _, _, typo, *_ in rows:
        wanted[locale].add(typo)
    docs = list(documents(root))
    for locale, sequences in docs:
        for tokens in sequences:
            collect(tokens, wanted[locale], found[locale])
    contexts = {
        (loc, w): next(iter(v))
        for loc, group in found.items()
        for w, v in group.items()
        if len(v) == 1
    }
    info = {(loc, k, w): v for loc, k, w, v in features(rows, contexts, docs)}
    return contexts, info


def weighted(item, word_weight, pair_weight):
    count, left, right = item
    return word_weight * log2(1 + count) + pair_weight * sum(
        log2(1 + 100 * n / (100 + count)) for n in (left, right)
    )


def decisions(root, tables, grid=False):
    rows = list(samples(root, grid))
    if not grid:
        actual = Counter((row[0], row[5]) for row in rows if row[1] == "inflection")
        expected = Counter(
            (locale, line.split("\t")[0])
            for locale in ("de_DE", "it_IT")
            for line in (root / "inflection/core/input" / f"{locale}.cases")
            .read_text()
            .splitlines()
        )
        if not expected or actual != expected:
            raise ValueError("Incomplete inflection predictions")
    yield from rank_rows(root, tables, rows, learner_documents, grid)


def rank_rows(root, tables, rows, documents, grid=False):
    contexts, info = evidence(root, rows, documents)
    last = None
    for locale, kind, n, target, old, typo, words, raw, other, challenger in rows:
        if locale != last:
            freq, pairs = counts(root, tables, locale[:2])
            last = locale
        left, right = contexts.get((locale, typo), ("", ""))
        ctx = [support(w, left, right, freq, pairs) for w in words]
        base, prior = choose(locale, typo, words, old, raw, other, n, ctx)
        order = reorder(locale, typo, words, old, raw, n)
        protected = old and base != max(range(old), key=raw.__getitem__)
        before = promote(
            typo, words, order, raw, other, challenger, ctx, prior, protected
        )

        if protected:
            raise ValueError("Unexpected override outside Portuguese")
        select = partial(decide, order, before, raw, other, challenger, ctx)
        terms = info[locale, kind, typo]
        prev = select([bonus(t, 0, False) for t in terms])
        weights = (
            [(u, b) for u in (0.2, 0.4, 0.6, 0.8, 1) for b in (1, 2, 3, 4)]
            if grid
            else [(0.6, 1)]
        )
        for u, b in weights:
            current = select([weighted(t, u, b) for t in terms])
            yield locale, kind, typo, words, target, before, prev, current, u, b


def measure(root, tables, grid=False):
    stats = defaultdict(Counter)
    for locale, kind, _, _, target, before, prev, current, u, b in decisions(
        root, tables, grid
    ):
        a = target >= 0 and target == prev
        c = target >= 0 and target == current
        key = (u, b) if grid else (locale, kind)
        stats[key].update(
            N=1,
            pool=int(target >= 0),
            initial=int(target >= 0 and before == target),
            prior=int(a),
            current=int(c),
            won=int(c and not a),
            lost=int(a and not c),
        )
    return stats


if __name__ == "__main__":
    grid = sys.argv[3:] == ["--grid"]
    data = measure(Path(sys.argv[1]), Path(sys.argv[2]), grid)
    fields = ["N", "pool", "initial", "prior", "current", "won", "lost"]
    table(
        (["Word", "Pair"] if grid else ["Locale", "Source"]) + fields,
        (
            [str(a), str(b), *(str(row[k]) for k in fields)]
            for (a, b), row in sorted(data.items())
        ),
    )
