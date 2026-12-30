"""Fit one synthetic model per language and score disjoint candidate lists."""
from collections import defaultdict
from pathlib import Path
import sys

from learn_errors import export, fit, fold, read, scores


def evaluate(path, locale, cases, weights, records, reference):
    rows = path.read_text(encoding="utf-8").splitlines()
    if len(cases) != len(rows):
        raise ValueError(f"unexpected locale in {path}")
    before = after = top3 = ranked3 = 0
    for case, line in zip(cases, rows):
        values = scores(case, weights, 2)
        words = line.split("\t")[3::3]
        order = sorted(range(len(values)), key=values.__getitem__, reverse=True)
        before += case.correct == 0
        after += case.correct in order[:1]
        top3 += 0 <= case.correct < 3
        ranked3 += case.correct in order[:3]
        print(line, file=records)
        print(*(words[i] for i in order), sep="\t", file=reference)
    result = len(cases), before, after, top3, ranked3
    print(locale, path.name.split(".")[1], *result)
    return result


def qualifies(results):
    """Require independent evidence in every region before offering a pilot."""
    for suites in results.values():
        office = suites.get("office")
        if not office or office[0] < 100 or office[2] <= office[1]:
            return False
        for suite in ("test", "synthetic", "office"):
            n, first, ranked, three, ranked_three = suites[suite]
            if not n or ranked < first or ranked_three < three:
                return False
    return bool(results)


def run(directory):
    groups = defaultdict(list)
    for path in sorted(directory.glob("*.train")):
        groups[path.name[:2]].append(path.stem)
    print("locale suite cases plain1 model1 plain3 model3")
    with (directory / "cases").open("w", encoding="utf-8") as records, (
            directory / "order").open("w", encoding="utf-8") as reference:
        for code, locales in groups.items():
            training = []
            for locale in locales:
                data = read(directory / f"{locale}.train.out")[locale]
                training.extend(c for c in data if fold(c.target) != 0)
            seen = {word.casefold() for c in training for word in (c.typo, c.target)}
            usable = sum(0 <= c.correct < 10 and len(c.candidates) > 1 for c in training)
            if not usable:
                raise ValueError(f"no competitive lists for {code}")
            weights = fit(training, 2, [])
            export(directory / "models", code, weights, 2)
            print(code, "fit", len(training), usable, flush=True)
            results = defaultdict(dict)
            for locale in locales:
                source = directory / f"{locale}.train.out"
                sample = directory / f"{locale}.synthetic.out"
                with sample.open("w", encoding="utf-8") as out:
                    for line in source.read_text(encoding="utf-8").splitlines():
                        _, typo, target, *_ = line.split("\t")
                        if fold(target) == 0 and typo.casefold() not in seen:
                            print(line, file=out)
                for suite in ("test", "synthetic", "office"):
                    path = directory / f"{locale}.{suite}.out"
                    if suite == "office" and not path.exists():
                        continue
                    cases = read(path)[locale]
                    if not cases and suite != "office":
                        raise ValueError(f"empty {path}")
                    if any(w.casefold() in seen for c in cases for w in (c.typo, c.target)):
                        raise ValueError(f"training overlap in {path}")
                    results[locale][suite] = evaluate(path, locale, cases, weights, records, reference)
            print(code, "pilot" if qualifies(results) else "hold")


if __name__ == "__main__":
    run(Path(sys.argv[1]))
