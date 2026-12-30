"""External evaluation. Fit on MERLIN only and score WikiEdits once."""

import json
import sys
from collections import Counter
from contextlib import redirect_stdout
from pathlib import Path

from choice_challenger import enriched
from first_choice import experiment
from form_candidates import evaluate, expand_rows
from form_ranking import measure, prepare, report, score_rows
from inflection_report import rank_rows
from wiki_inputs import LANG, seen_words


def export(root):
    with (root / "wiki/models.jsonl").open("w") as out, redirect_stdout(out):
        experiment(root, challenger=enriched, validation="wiki")


def documents(root):
    with (root / "wiki/originals.jsonl").open() as stream:
        yield from map(json.loads, stream)


def models(root):
    with (root / "wiki/models.jsonl").open() as stream:
        yield from map(json.loads, stream)


def labels(root, locale):
    path = root / "wiki/core/input" / f"{locale}.cases"
    return {
        ("wiki", x): y
        for x, y in (line.split("\t") for line in path.read_text().splitlines())
    }


def verify(root, rows):
    seen = seen_words(root)
    expected = Counter()
    for locale in LANG.values():
        for (kind, x), y in labels(root, locale).items():
            if {x.casefold(), y.casefold()} & seen:
                raise ValueError("Evaluation overlaps earlier samples")
            expected[locale, kind, x] += 1
    if sum(expected.values()) != 117 or expected != Counter(
        (r[0], r[1], r[5]) for r in rows
    ):
        raise ValueError("Incomplete external predictions")


def external(root, tables):
    rows = list(models(root))
    verify(root, rows)
    ranked = list(rank_rows(root, tables, rows, documents))
    expanded = list(expand_rows(root, tables, ranked, documents, labels))
    return list(prepare(root, tables, expanded, documents, models))


def validate(training, test):
    if len(training) != 2084:
        raise ValueError("Incomplete MERLIN training pool")
    seen = {w.casefold() for row in training for w in (row[2], row[-1])}
    if any(w.casefold() in seen for row in test for w in (row[2], row[-1])):
        raise ValueError("MERLIN overlap")
    train = [
        (v, w == goal)
        for _, _, goal, _, _, words, features, _ in training
        for v, w in zip(features, words, strict=True)
    ]
    predictions = list(score_rows(train, test))
    from rapidfuzz.distance import DamerauLevenshtein

    close = [
        pred
        for row, pred in zip(test, predictions, strict=True)
        if DamerauLevenshtein.distance(row[-1], row[2]) <= 2
    ]
    for title, subset in (
        ("All edits", predictions),
        ("Exploratory: at most two edits", close),
    ):
        print(f"\n## {title}\n")
        report(measure(subset))
        for locale in LANG.values():
            group = [r for r in subset if r[0] == locale]
            print(
                locale,
                "targets in pool",
                sum(r[2] in r[5] for r in group),
                file=sys.stderr,
            )
    return predictions


if __name__ == "__main__":
    root, tables = map(Path, sys.argv[1:3])
    export(root)
    training = list(prepare(root, tables, list(evaluate(root, tables))))
    validate(training, external(root, tables))
