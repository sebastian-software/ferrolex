"""Select shared priors on development data, then check frozen weights on new lists."""
from collections import defaultdict
from itertools import product
from pathlib import Path
import sys

from catalog_models import qualifies
from learn_errors import edits, export, read, scores

DEVELOPMENT = ("office", "test", "synthetic")
FRESH = ("reserve", "rules")
# Fixed before opening the new probes. Coefficients multiply rank, unseen
# and log frequency features as described in docs/multilingual-ranking.md.
CHOSEN = (8, 1, 4)


def load(path):
    header, values, *rows = path.read_text(encoding="utf-8").splitlines()
    if header != f"ferrolex-errors-v2\t{path.name[:2]}":
        raise ValueError(f"wrong model: {path}")
    names = ("rank frequency distance initial ending unseen swap replace omit insert "
             "prefix suffix vowels").split()
    if len(values.split()) != len(names):
        raise ValueError(f"invalid weights: {path}")
    weights = dict(zip(names, map(float, values.split("\t"))))
    for row in rows:
        a, b, weight = row.split("\t")
        change, = edits(a, b)
        weights[change] = float(weight)
    return weights


def adjust(weights, choice):
    rank, unseen, frequency = choice
    return dict(weights, rank=weights["rank"] + rank,
                unseen=weights["unseen"] * unseen, frequency=weights["frequency"] + frequency)


def grid(directory):
    choices = list(product((0, 2, 4, 6, 8, 12), (0, .25, .5, 1), (0, 1, 2, 4)))
    hits = dict.fromkeys(choices, 0)
    for path in sorted(directory.glob("*.office.out")):
        weights = load(directory / "models" / f"{path.name[:2]}.errors-v2.tsv")
        cases = read(path)[path.name.split(".")[0]]
        for choice in choices:
            model = adjust(weights, choice)
            # Scores are linear. Restrict the search to the original development rows.
            for case in cases:
                values = scores(case, model, 2)
                if values and values.index(max(values)) == case.correct:
                    hits[choice] += 1
    return max(hits, key=hits.get)


def passes(suites):
    if not qualifies(suites):
        return False
    for rows in suites.values():
        external = [rows[key] for key in FRESH if key in rows]
        if sum(row[0] for row in external) < 50:
            return False
        if any(after < before or top3 < plain3 for _, before, after, plain3, top3 in external):
            return False
        if sum(row[2] - row[1] for row in external) <= 0:
            return False
    return True


def measure(path, original, model, records, order):
    locale, suite, _ = path.name.split(".")
    cases = read(path)[locale]
    lines = path.read_text(encoding="utf-8").splitlines()
    if len(lines) != len(cases):
        raise ValueError(f"mixed locales: {path}")
    plain = old = new = plain3 = old3 = new3 = wins = losses = 0
    for c, line in zip(cases, lines):
        words = line.split("\t")[3::3]
        values = scores(c, model, 2)
        ranked = sorted(range(len(values)), key=values.__getitem__, reverse=True)
        baseline = scores(c, original, 2)
        previous = sorted(range(len(baseline)), key=baseline.__getitem__, reverse=True)
        plain += c.correct == 0
        old += c.correct in previous[:1]
        new += c.correct in ranked[:1]
        plain3 += 0 <= c.correct < 3
        old3 += c.correct in previous[:3]
        new3 += c.correct in ranked[:3]
        wins += c.correct in ranked[:1] and c.correct != 0
        losses += c.correct not in ranked[:1] and c.correct == 0
        print(line, file=records)
        print(*(words[i] for i in ranked), sep="\t", file=order)
    print(locale, suite, len(cases), plain, old, new, plain3, old3, new3, wins, losses)
    return len(cases), plain, new, plain3, new3


def run(directory):
    output = directory / "calibrated"
    output.mkdir(exist_ok=True)
    print("locale suite n plain original calibrated plain3 original3 calibrated3 wins losses")
    with (output / "cases").open("w", encoding="utf-8") as records, (
            output / "order").open("w", encoding="utf-8") as order:
        for path in sorted((directory / "models").glob("*.errors-v2.tsv")):
            code = path.name[:2]
            original = load(path)
            weights = adjust(original, CHOSEN)
            export(output, code, weights, 2)
            result = defaultdict(dict)
            for source in sorted(directory.glob(f"{code}*.train")):
                for suite in DEVELOPMENT + FRESH:
                    data = source.with_suffix(f".{suite}.out")
                    if data.exists():
                        result[source.stem][suite] = measure(data, original, weights, records, order)
            print(code, "pass" if passes(result) else "hold")


if __name__ == "__main__":
    root = Path(sys.argv[1])
    if "--grid" in sys.argv:
        print(grid(root))
    else:
        run(root)
