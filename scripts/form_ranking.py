"""Grouped ranking of the frozen two-pass learner pools."""

import sys
from collections import Counter, defaultdict
from math import log2
from os.path import commonprefix
from pathlib import Path

from catalog_report import table
from catalog_study import counts
from catalog_vectors import fold
from first_context import learner_documents
from first_report import support
from form_candidates import evaluate, index_docs, promote
from inflection_report import samples


def vector(x, w, docs, freq, pairs):
    from rapidfuzz.distance import DamerauLevenshtein, Levenshtein

    totals, excluded, contexts = docs
    left, right = contexts.get(x, ("", ""))

    def count(k):
        return totals[k] - sum(d[k] for d in excluded.get(x.lower(), ()))

    key = w.lower()
    a, b = fold(x), fold(w)
    common = len(commonprefix([a, b]))
    suffix = len(commonprefix([a[::-1], b[::-1]]))
    d = DamerauLevenshtein.distance(a, b)
    f = count(key)
    l, r = count(left + " " + key), count(key + " " + right)
    return [
        d,
        Levenshtein.distance(a, b),
        DamerauLevenshtein.distance(x.lower(), key),
        d / max(len(a), len(b), 1),
        common,
        suffix,
        len(a) - common,
        len(b) - common,
        len(a) - suffix,
        len(b) - suffix,
        len(b) - len(a),
        len(a),
        len(b),
        w.isalpha(),
        w.istitle(),
        x.istitle() == w.istitle(),
        w.isupper(),
        x.isupper(),
        a[:1] == b[:1],
        a[-1:] == b[-1:],
        log2(1 + freq[key]),
        log2(1 + f),
        log2(1 + l),
        log2(1 + r),
        log2(1 + (l + r) * 100 / (100 + f)),
        support(w, left, right, freq, pairs),
    ]


def prepare(root, tables, rows, documents=learner_documents, models=samples):
    pools = {(l, k, x): words for l, k, _, _, _, x, words, *_ in models(root)}
    for locale in ("de_DE", "it_IT"):
        group = [r for r in rows if r[0] == locale]
        if not group:
            continue
        docs = index_docs(
            (seq for lang, seq in documents(root) if lang == locale),
            {r[-1] for r in group},
        )
        freq, pairs = counts(root, tables, locale[:2])
        for _, kind, goal, winner, target, extra, base, x in group:
            previous = promote(x, winner, extra, base)
            old = pools[locale, kind, x]
            words = old + [w for _, w in extra]
            features = [vector(x, w, docs, freq, pairs) for w in words]
            yield locale, kind, goal, previous, len(old), words, features, x


def folds(rows):
    from hashlib import sha256

    # Join both sides transitively so a word cannot connect training to evaluation.
    parent = {}

    def find(w):
        while parent.setdefault(w, w) != w:
            w = parent[w]
        return w

    for _, _, goal, *_, typo in rows:
        a, b = sorted((find(goal.casefold()), find(typo.casefold())))
        parent[b] = a
    return [sha256(find(r[-1].casefold()).encode()).digest()[0] % 5 for r in rows]


def predict(rows):
    groups = folds(rows)
    for i in range(5):
        train = [
            (v, w == goal)
            for group, (_, _, goal, _, _, words, features, _) in zip(groups, rows)
            if group != i
            for v, w in zip(features, words)
        ]
        held = [r for group, r in zip(groups, rows) if group == i]
        yield from score_rows(train, held)


def fit_ranker(train):
    from sklearn.ensemble import HistGradientBoostingClassifier

    model = HistGradientBoostingClassifier(
        max_leaf_nodes=12,
        max_iter=100,
        l2_regularization=1,
        early_stopping=False,
        random_state=0,
    )
    model.fit(*zip(*train))
    return model


def score_rows(train, test):
    model = fit_ranker(train)
    held = [r[:-1] for r in test]
    scores = iter(model.decision_function([v for *_, vs in held for v in vs]))
    for locale, kind, goal, prior, split, words, features in held:
        yield (
            locale,
            kind,
            goal,
            prior,
            split,
            words,
            [next(scores) for _ in features],
        )


def choose(previous, words, scores):
    if not previous:
        return previous
    best = max(range(len(words)), key=scores.__getitem__)
    return words[best] if scores[best] > scores[words.index(previous)] + 2 else previous


def measure(rows):
    stats = defaultdict(Counter)
    for locale, kind, goal, prior, split, words, scores in rows:
        new = choose(prior, words, scores)
        recovered = goal in words[split:]
        stats[locale, kind].update(
            N=1,
            prior=int(prior == goal),
            current=int(new == goal),
            won=int(new == goal != prior),
            lost=int(prior == goal != new),
            changed=int(prior != new),
            prior_extra=int(prior == goal and recovered),
            current_extra=int(new == goal and recovered),
        )
    return stats


def report(stats):
    fields = [
        "N",
        "prior",
        "current",
        "won",
        "lost",
        "changed",
        "prior_extra",
        "current_extra",
    ]
    table(
        ["Locale", "Source", *fields],
        ([a, b, *(str(v[k]) for k in fields)] for (a, b), v in sorted(stats.items())),
    )


if __name__ == "__main__":
    root, tables = map(Path, sys.argv[1:3])
    rows = list(evaluate(root, tables))
    data = list(prepare(root, tables, rows))
    if len(data) != len(rows) or len(data) != 2084:
        raise ValueError("Incomplete learner data")
    report(measure(predict(data)))
