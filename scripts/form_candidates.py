"""Offline recovery of missing German and Italian forms from other original texts."""

import sys
from collections import Counter, defaultdict
from math import log2
from pathlib import Path

from catalog_report import table
from catalog_study import accepted_words, counts
from catalog_vectors import fold
from domain_counts import terms
from first_context import collect, learner_documents
from form_index import FormIndex
from inflection_report import decisions, weighted


def index_docs(docs, wanted):
    totals = Counter()
    excluded = defaultdict(list)
    found = defaultdict(set)
    keys = {w.lower() for w in wanted}
    for sequences in docs:
        row = Counter(terms(sequences))
        totals.update(row)
        for key in keys.intersection(row):
            excluded[key].append(row)
        for tokens in sequences:
            collect(tokens, wanted, found)
    contexts = {w: next(iter(v)) for w, v in found.items() if len(v) == 1}
    return totals, excluded, contexts


def retrieve(typo, words, winner, index, vocab, freq, docs):
    from rapidfuzz import process
    from rapidfuzz.distance import Levenshtein

    key = fold(typo)
    totals, excluded, contexts = docs
    left, right = contexts.get(typo, ("", ""))
    skip = excluded.get(typo.lower(), ())

    def count(k):
        value = totals[k]
        for doc in skip:
            value -= doc[k]
        return value

    title = typo.istitle()

    def score(w, low, d, shared):
        evidence = weighted(
            (
                count(low),
                count(left + " " + low) if left else 0,
                count(low + " " + right) if right else 0,
            ),
            0.6,
            1,
        )
        return (
            evidence
            + 0.2 * log2(1 + freq[low])
            + shared * 0.5
            - 2 * d
            - int(w.istitle() != title)
        )

    def prefix(stem):
        for i, (a, b) in enumerate(zip(key, stem)):
            if i == 4 or a != b:
                return i
        return min(4, len(key), len(stem))

    limit = min(4, max(2, len(key) // 2))
    skip_words = set(words) | {typo}
    candidates = []
    for stem, distance, _ in process.extract_iter(
        key,
        list(vocab.candidates(key, limit)),
        scorer=Levenshtein.distance,
        score_cutoff=limit,
    ):
        shared = prefix(stem)
        for w in index[stem]:
            low = w.lower()
            if w not in skip_words and (freq[low] or count(low)):
                candidates.append((score(w, low, distance, shared), w))
    candidates.sort(key=lambda t: (-t[0], t[1]))
    base = float("-inf")
    if winner:
        stem = fold(winner)
        base = score(
            winner, winner.lower(), Levenshtein.distance(key, stem), prefix(stem)
        )
    return candidates[:12], base


def targets(root, locale):
    result = {}
    for folder in (root, root / "first-holdout", root / "inflection"):
        path = folder / "core/input" / locale
        if not path.with_suffix(".cases").exists():
            continue
        for line, kind in zip(
            path.with_suffix(".cases").read_text().splitlines(),
            path.with_suffix(".sources").read_text().splitlines(),
            strict=True,
        ):
            x, y = line.split("\t")[:2]
            result[kind, x] = y
    return result


def evaluate(root, tables):
    rows = list(decisions(root, tables))
    yield from expand_rows(root, tables, rows, learner_documents, targets)


def search_index(root, locale, freq, docs, valid):
    vocab = {
        w for pool in (freq, docs[0]) for w in pool if w.isalpha() and 2 <= len(w) <= 24
    }
    vocab.update(w.capitalize() for w in list(vocab))
    index = defaultdict(list)
    accepted = (
        accepted_words(root, locale, sorted(vocab))
        if valid is None
        else valid.intersection(vocab)
    )
    for w in sorted(accepted):
        index[fold(w)].append(w)
    keys = FormIndex(index)
    return index, keys


def expand_rows(root, tables, rows, documents, labels_for, valid=None):
    for locale in ("de_DE", "it_IT"):
        group = [r for r in rows if r[0] == locale]
        if not group:
            continue
        docs = index_docs(
            (seq for lang, seq in documents(root) if lang == locale),
            {r[2] for r in group},
        )
        freq, _ = counts(root, tables, locale[:2])
        index, keys = search_index(root, locale, freq, docs, valid)
        labels = labels_for(root, locale)
        for _, kind, typo, words, target, _, _, current, *_ in group:
            winner = words[current] if current >= 0 else ""
            candidates, base = retrieve(typo, words, winner, index, keys, freq, docs)
            goal = labels[kind, typo]
            if (words.index(goal) if goal in words else -1) != target:
                raise ValueError("Mismatched reference")
            yield locale, kind, goal, winner, target, candidates, base, typo


def promote(typo, winner, candidates, base):
    from rapidfuzz.distance import Levenshtein

    if not candidates:
        return winner
    score, best = candidates[0]
    if not winner:
        return best
    key = fold(typo)
    if " " in winner:
        margin = 3
    elif typo.lower()[:2] != best.lower()[:2]:
        return winner
    elif Levenshtein.distance(key, fold(best)) <= Levenshtein.distance(
        key, fold(winner)
    ):
        margin = 3
    else:
        margin = 5
    return best if score > base + margin else winner


def report(rows):
    stats = defaultdict(Counter)
    for locale, kind, goal, winner, target, candidates, base, typo in rows:
        new = promote(typo, winner, candidates, base)
        stats[locale, kind].update(
            N=1,
            prior_pool=int(target >= 0),
            added=int(any(w == goal for _, w in candidates)),
            prior=int(winner == goal),
            current=int(new == goal),
            won=int(new == goal != winner),
            lost=int(winner == goal != new),
            changed=int(winner != new),
        )
    fields = ["N", "prior_pool", "added", "prior", "current", "won", "lost", "changed"]
    table(
        ["Locale", "Source", *fields],
        ([a, b, *(str(v[k]) for k in fields)] for (a, b), v in sorted(stats.items())),
    )


if __name__ == "__main__":
    root, tables = map(Path, sys.argv[1:3])
    report(evaluate(root, tables))
