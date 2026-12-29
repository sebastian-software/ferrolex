"""Cross-validate an offline spelling reranker on exported candidate lists."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
from math import exp, log2
from pathlib import Path
from random import Random
from typing import NamedTuple


class Case(NamedTuple):
    typo: str
    target: str
    correct: int
    candidates: list


def edits(word, typo):
    """Trace one minimum-cost alignment from intended spelling to input."""
    a, b = word.lower(), typo.lower()
    d = [list(range(len(b) + 1))]
    for i, x in enumerate(a, 1):
        row = [i]
        for j, y in enumerate(b, 1):
            cost = min(row[-1] + 1, d[-1][j] + 1, d[-1][j - 1] + (x != y))
            if i >= 2 and j >= 2 and a[i - 2:i] == b[j - 2:j][::-1]:
                cost = min(cost, d[i - 2][j - 2] + 1)
            row.append(cost)
        d.append(row)

    i, j = len(a), len(b)
    while i or j:
        if i and j and a[i - 1] == b[j - 1]:
            i, j = i - 1, j - 1
            continue
        if (i >= 2 and j >= 2 and a[i - 2:i] == b[j - 2:j][::-1]
                and d[i][j] == d[i - 2][j - 2] + 1):
            kind, x, y = "swap", 2, 2
        elif i and j and d[i][j] == d[i - 1][j - 1] + 1:
            kind, x, y = "replace", 1, 1
        elif i and d[i][j] == d[i - 1][j] + 1:
            kind, x, y = "omit", 1, 0
        else:
            kind, x, y = "insert", 0, 1
        yield kind, a[i - x:i], b[j - y:j]
        i, j = i - x, j - y


def features(typo, word, position, count, cost):
    base = dict(rank=1 / (1 + position), frequency=log2(count) / 8,
                distance=cost / 8, initial=int(word[0] != typo[0]),
                ending=int(word[-1] != typo[-1]), unseen=int(count == 1))
    errors = Counter()
    for change in edits(word, typo):
        errors[change[0]] += 1
        errors[change] += 1
    return base, {**base, **errors}


def read(path):
    groups = defaultdict(list)
    with open(path, encoding="utf-8") as rows:
        for line in rows:
            locale, typo, target, *items = line.rstrip("\n").split("\t")
            words = items[::3]
            candidates = []
            for i, word in enumerate(words):
                count, cost = map(int, items[3*i+1:3*i+3])
                candidates.append(features(typo, word, i, count, cost))
            correct = words.index(target) if target in words else -1
            groups[locale].append(Case(typo, target, correct, candidates))
    return groups


def scores(case, weights, mode):
    return [sum(weights.get(k, 0) * v for k, v in pair[mode].items())
            for pair in case.candidates]


def train(cases, mode):
    # Maximize the conditional probability of the target within each list.
    usable = [c for c in cases if c.correct >= 0 and len(c.candidates) > 1]
    weights = defaultdict(float)
    rng = Random(359)
    for epoch in range(8):
        rng.shuffle(usable)
        for case in usable:
            logits = scores(case, weights, mode)
            peak = max(logits)
            masses = [exp(x - peak) for x in logits]
            total = sum(masses)
            for i, pair in enumerate(case.candidates):
                step = 0.1 / (epoch + 1)**0.5 * ((i == case.correct) - masses[i] / total)
                for k, v in pair[mode].items():
                    weights[k] += step * v
    return weights


def fold(target):
    return int.from_bytes(sha256(target.casefold().encode()).digest(), "big") % 5


def evaluate(training, test):
    totals = Counter()
    for mode in (0, 1):
        weights = train(training, mode)
        for case in test:
            values = scores(case, weights, mode)
            order = sorted(range(len(values)), key=values.__getitem__, reverse=True)
            hit = case.correct in order[:1]
            totals[mode, "first"] += hit
            totals[mode, "three"] += case.correct in order[:3]
            totals[mode, "wins"] += hit and case.correct != 0
            totals[mode, "losses"] += not hit and case.correct == 0
    return totals


def export(directory, language, weights):
    directory.mkdir(parents=True, exist_ok=True)
    names = ("rank", "frequency", "distance", "initial", "ending", "unseen",
             "swap", "replace", "omit", "insert")
    with (directory / f"{language}.errors.tsv").open("w", encoding="utf-8") as out:
        print("ferrolex-errors-v1", language, sep="\t", file=out)
        print(*(weights.get(k, 0) for k in names), sep="\t", file=out)
        for key in sorted(k for k in weights if isinstance(k, tuple)):
            _, source, typed = key
            print(source, typed, weights[key], sep="\t", file=out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("observed")
    parser.add_argument("--test", help="evaluate on disjoint data instead of cross-validation")
    parser.add_argument("--reference", type=Path, help="write ordered test lists for Rust replay")
    parser.add_argument("--export", type=Path, help="fit full English and German models")
    args = parser.parse_args()
    if args.reference and not args.test:
        parser.error("--reference requires --test")
    observed = read(args.observed)
    reference = {}
    if args.export:
        for locale, training in observed.items():
            if locale not in ("en_US", "de_DE"):
                parser.error("export expects en_US or de_DE training data")
            export(args.export, locale[:2], train(training, 1))
    print("locale mode cases top1 top3 wins_vs_expanded losses_vs_expanded")
    for locale, cases in (read(args.test) if args.test else observed).items():
        if args.test:
            training = observed["de_DE" if locale == "de_AT" else locale]
            seen = {s.casefold() for c in training for s in (c.typo, c.target)}
            if any(s.casefold() in seen for c in cases for s in (c.typo, c.target)):
                raise ValueError("training and test words overlap")
            totals = evaluate(training, cases)
            if args.reference:
                weights = train(training, 1)
                reference[locale] = iter([scores(c, weights, 1) for c in cases])
        else:
            totals = Counter()
            for group in range(5):
                training = [c for c in cases if fold(c.target) != group]
                test = [c for c in cases if fold(c.target) == group]
                totals.update(evaluate(training, test))
        print(locale, "expanded", len(cases), sum(c.correct == 0 for c in cases),
              sum(0 <= c.correct < 3 for c in cases), 0, 0)
        for mode, name in enumerate(("signals", "errors")):
            print(locale, name, len(cases),
                  *(totals[mode, key] for key in ("first", "three", "wins", "losses")))

    if args.reference:
        with open(args.test, encoding="utf-8") as rows, args.reference.open("w", encoding="utf-8") as out:
            for line in rows:
                locale, _, _, *items = line.rstrip("\n").split("\t")
                values = next(reference[locale])
                words = items[::3]
                order = sorted(range(len(words)), key=values.__getitem__, reverse=True)
                print(*(words[i] for i in order), sep="\t", file=out)


if __name__ == "__main__":
    main()
