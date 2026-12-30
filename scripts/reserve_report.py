"""One fixed paired comparison per frozen source, with target-cluster bootstrap."""

import json
import sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from contextlib import redirect_stdout
from pathlib import Path

from catalog_vectors import fold
from choice_challenger import enriched
from first_choice import experiment
from form_candidates import evaluate, expand_rows
from form_index import NativeBatch
from form_ranking import choose, measure, prepare, score_rows
from inflection_report import rank_rows
from reserve_inputs import load_cases
from wiki_inputs import LANG


def split(root):
    cases = load_cases(root)
    skipped = Counter()
    for locale in LANG.values():
        path = root / "reserve-run/core/input" / f"{locale}.cases.out"
        for line in path.read_text().splitlines():
            x, y, _, _, status, *_ = line.split("\t")
            if cases[locale, x]["target"] != y:
                raise ValueError("Reference mismatch")
            if status in ("AcceptedInput", "RejectedTarget"):
                row = cases.pop((locale, x))
                skipped[locale, row["source"], status] += 1
    groups = defaultdict(list)
    with (root / "reserve-run/models.jsonl").open() as stream:
        for row in map(json.loads, stream):
            locale, kind, _, _, _, x, *_ = row
            ref = cases.pop((locale, x))
            if kind != "external":
                raise ValueError("Unexpected model row")
            groups[locale, ref["source"]].append((row, ref["target"]))
    if cases:
        raise ValueError("Missing predictions")
    return groups, skipped


def features(args):
    root, tables, locale, source, group = args
    folder = root / "reserve-run"

    def documents(root):
        if source != "dyslist":
            with (folder / f"{source}-{locale}.jsonl").open() as stream:
                for doc in map(json.loads, stream):
                    yield locale, [doc]

    rows = [row for row, _ in group]
    labels = {(r[1], r[5]): y for r, y in group}
    valid = set((folder / f"{locale}.valid").read_text().splitlines())
    ranked = list(rank_rows(root, tables, rows, documents))

    def search(keys):
        return NativeBatch(keys, (fold(r[2]) for r in ranked))

    expanded = list(
        expand_rows(root, tables, ranked, documents, lambda *_: labels, valid, search)
    )
    data = list(prepare(root, tables, expanded, documents, lambda _: rows))
    path = folder / f"{source}-{locale}.features"
    if len(data) != len(group):
        raise ValueError("Incomplete candidates")
    path.write_text(json.dumps([(l, source, *rest) for l, _, *rest in data]))
    return path


def test_rows(root, tables):
    groups, skipped = split(root)
    jobs = [
        (root, tables, l, s, g)
        for (l, s), g in sorted(groups.items(), key=lambda item: -len(item[1]))
    ]
    with ProcessPoolExecutor(max_workers=3) as pool:
        data = [
            row
            for path in pool.map(features, jobs)
            for row in json.loads(path.read_text())
        ]
    return data, skipped


def compare(training, test):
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
    return list(score_rows(train, test))


def intervals(rows):
    import numpy as np

    # Draw whole target clusters, preserving their multiplicities.
    clusters = defaultdict(Counter)
    for _, _, goal, previous, _, words, scores in rows:
        new = choose(previous, words, scores)
        clusters[goal.casefold()].update(
            n=1, d=int(new == goal) - int(previous == goal)
        )
    if len(clusters) < 30:
        return "—"
    data = np.array([[v["n"], v["d"]] for _, v in sorted(clusters.items())])
    rng = np.random.default_rng(422)
    ratios = []
    for _ in range(100):
        sample = data[rng.integers(len(data), size=(100, len(data)))].sum(axis=1)
        ratios.extend(100 * sample[:, 1] / sample[:, 0])
    low, high = np.quantile(ratios, [0.025, 0.975])
    return f"{low:+.2f} to {high:+.2f}"


def report(rows, skipped):
    stats = measure(rows)
    print(
        "| Locale | Source | N | Pool | #421 | #422 | Won | Lost | Changed | Delta (pp) | 95% interval (pp) |"
    )
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |")
    for (locale, source), v in sorted(stats.items()):
        group = [r for r in rows if r[:2] == (locale, source)]
        pool = sum(r[2] in r[5] for r in group)
        delta = 100 * (v["current"] - v["prior"]) / v["N"]
        print(
            f"| {locale} | {source} | {v['N']} | {pool} | {v['prior']} | {v['current']} | {v['won']} | {v['lost']} | {v['changed']} | {delta:+.2f} | {intervals(group)} |"
        )
    for key, n in sorted(skipped.items()):
        print(*key, n, file=sys.stderr)


if __name__ == "__main__":
    root, tables = map(Path, sys.argv[1:3])
    with (
        (root / "reserve-run/models.jsonl").open("w") as stream,
        redirect_stdout(stream),
    ):
        experiment(root, challenger=enriched, validation="external")
    test, skipped = test_rows(root, tables)
    training = list(prepare(root, tables, list(evaluate(root, tables))))
    report(compare(training, test), skipped)
