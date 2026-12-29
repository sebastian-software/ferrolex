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
    deduplicated: tuple = ()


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


def shared_start(a, b):
    return next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))


def features(typo, word, position, count, cost):
    base = dict(rank=1 / (1 + position), frequency=log2(count) / 8,
                distance=cost / 8, initial=int(word[0] != typo[0]),
                ending=int(word[-1] != typo[-1]), unseen=int(count == 1))
    errors = Counter()
    for change in edits(word, typo):
        errors[change[0]] += 1
        errors[change] += 1
    original = {**base, **errors}
    a, b = word.lower(), typo.lower()
    vowels = "aeiouyäöü"
    substitutions = sum(n for k, n in errors.items() if isinstance(k, tuple)
                        and k[0] == "replace" and k[1] in vowels and k[2] in vowels)
    return base, original, dict(original, prefix=shared_start(a, b) / len(b),
                                suffix=shared_start(a[::-1], b[::-1]) / len(b),
                                vowels=substitutions)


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
            lower = typo.lower()
            singles = {lower[:j] + lower[j+1:] for j in range(1, len(lower))
                       if lower[j] == lower[j-1]} if locale.startswith("de_") else set()
            matches = tuple(i for i, word in enumerate(words[:24]) if word.lower() in singles)
            groups[locale].append(Case(typo, target, correct, candidates, matches))
    return groups


def scores(case, weights, mode, *, training=False):
    values = [sum(weights.get(k, 0) * v for k, v in pair[mode].items())
              for pair in case.candidates[:24 if mode == 2 else 10]]
    # Inference prior only. Keep the published model training reproducible.
    if mode == 2 and not training:
        for i in case.deduplicated:
            values[i] += 1.5
    return values


def train(cases, mode):
    # Maximize the conditional probability of the target within each list.
    # Wider evaluation exports must reproduce the published ten-word training lists.
    usable = [c._replace(candidates=c.candidates[:10]) for c in cases
              if 0 <= c.correct < 10 and len(c.candidates) > 1]
    weights = defaultdict(float)
    squares = defaultdict(float)
    rng = Random(359)
    for epoch in range(8):
        rng.shuffle(usable)
        for case in usable:
            logits = scores(case, weights, mode, training=True)
            peak = max(logits)
            masses = [exp(x - peak) for x in logits]
            total = sum(masses)
            gradient = defaultdict(float)
            for i, pair in enumerate(case.candidates):
                residual = (i == case.correct) - masses[i] / total
                for k, v in pair[mode].items():
                    if mode == 2:
                        gradient[k] += residual * v
                    else:
                        weights[k] += 0.1 / (epoch + 1)**0.5 * residual * v
            # AdaGrad uses one update per feature and shortlist. A rare
            # confusion keeps a larger step than a frequent rank signal.
            for k, g in gradient.items():
                squares[k] += g * g
                weights[k] += 0.35 * g / (0.25 + squares[k])**0.5
    return weights


def fold(target):
    return int.from_bytes(sha256(target.casefold().encode()).digest(), "big") % 5


def fit(training, mode, extra):
    if mode != 2:
        return train(training, mode)
    targets = {c.target.casefold() for c in training}
    additions = [c for c in extra if c.target.casefold() in targets]
    # Average the logits of both models. The shared linear features let us
    # export one table, so inference still needs just one alignment.
    baseline = train(training, 1)
    contextual = train(training + additions, mode)
    return {k: (baseline.get(k, 0) + contextual.get(k, 0)) / 2
            for k in baseline.keys() | contextual.keys()}


def evaluate(training, test, extra=()):
    totals = Counter()
    for mode in (0, 1, 2):
        weights = fit(training, mode, extra)
        for case in test:
            values = scores(case, weights, mode)
            order = sorted(range(len(values)), key=values.__getitem__, reverse=True)
            hit = case.correct in order[:1]
            totals[mode, "first"] += hit
            totals[mode, "three"] += case.correct in order[:3]
            totals[mode, "wins"] += hit and case.correct != 0
            totals[mode, "losses"] += not hit and case.correct == 0
    return totals


def export(directory, language, weights, version):
    directory.mkdir(parents=True, exist_ok=True)
    names = ("rank", "frequency", "distance", "initial", "ending", "unseen",
             "swap", "replace", "omit", "insert")
    if version == 2:
        names += ("prefix", "suffix", "vowels")
    kind = "errors" if version == 1 else "errors-v2"
    with (directory / f"{language}.{kind}.tsv").open("w", encoding="utf-8") as out:
        print(f"ferrolex-errors-v{version}", language, sep="\t", file=out)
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
    parser.add_argument("--version", type=int, choices=(1, 2), default=1,
                        help="model for export and reference output")
    parser.add_argument("--augment", help="training-only candidate lists for v2")
    args = parser.parse_args()
    if args.reference and not args.test:
        parser.error("--reference requires --test")
    observed = read(args.observed)
    extra = read(args.augment) if args.augment else defaultdict(list)
    reference = {}
    if args.export:
        for locale, training in observed.items():
            if locale not in ("en_US", "de_DE"):
                parser.error("export expects en_US or de_DE training data")
            export(args.export, locale[:2], fit(training, args.version, extra[locale]), args.version)
    print("locale mode cases top1 top3 wins_vs_expanded losses_vs_expanded")
    for locale, cases in (read(args.test) if args.test else observed).items():
        if args.test:
            language = "de_DE" if locale == "de_AT" else locale
            training = observed[language]
            seen = {s.casefold() for c in training + extra[language] for s in (c.typo, c.target)}
            if any(s.casefold() in seen for c in cases for s in (c.typo, c.target)):
                raise ValueError("training and test words overlap")
            totals = evaluate(training, cases, extra[language])
            if args.reference:
                weights = fit(training, args.version, extra[language])
                reference[locale] = iter([scores(c, weights, args.version) for c in cases])
        else:
            totals = Counter()
            for group in range(5):
                training = [c for c in cases if fold(c.target) != group]
                test = [c for c in cases if fold(c.target) == group]
                totals.update(evaluate(training, test, extra[locale]))
        print(locale, "expanded", len(cases), sum(c.correct == 0 for c in cases),
              sum(0 <= c.correct < 3 for c in cases), 0, 0)
        for mode, name in enumerate(("signals", "errors", "errors-v2")):
            print(locale, name, len(cases),
                  *(totals[mode, key] for key in ("first", "three", "wins", "losses")))

    if args.reference:
        with open(args.test, encoding="utf-8") as rows, args.reference.open("w", encoding="utf-8") as out:
            for line in rows:
                locale, _, _, *items = line.rstrip("\n").split("\t")
                values = next(reference[locale])
                words = items[::3]
                order = sorted(range(len(values)), key=values.__getitem__, reverse=True)
                order.extend(range(len(values), len(words)))
                print(*(words[i] for i in order), sep="\t", file=out)


if __name__ == "__main__":
    main()
