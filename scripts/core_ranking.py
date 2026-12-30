"""Paired, language-disjoint evaluation of core-language features."""

import json
import sys
from collections import defaultdict
from pathlib import Path

from catalog_study import metrics
from catalog_transfer import scores
from core_inputs import LOCALES

TRAIN = {"dev", "office", "rules", "reserve", "cases"}


def load(root):
    data = []
    labels = []
    training = []
    rows = []
    for locale in LOCALES:
        counter = 0
        base = root / "core/input" / locale
        sources = base.with_suffix(".sources").read_text().splitlines()
        cases = (base.with_suffix(".cases")).read_text().splitlines()
        exported = base.with_suffix(".cases.out").read_text().splitlines()
        if cases != ["\t".join(line.split("\t")[:2]) for line in exported]:
            raise ValueError(f"{locale}: mismatched Ferrolex probes")
        for line in (root / "core/vectors" / locale).read_text().splitlines():
            kind, n, target, features = json.loads(line)
            start = len(data)
            for i, vec in enumerate(features):
                data.append(vec[:3] + vec[4:])
                labels.append(i == target)
                training.append(
                    locale[:2]
                    if kind in TRAIN and target >= 0 and len(features) > 1
                    else ""
                )
            if kind != "dev":
                reference = False
                if kind not in {"devtest", "cases"}:
                    if sources[counter] != kind:
                        raise ValueError(f"{locale}: source order")
                    reference = counter < 100
                    counter += 1
                rows.append((locale, kind, n, target, start, len(data), reference))
        if counter != len(sources):
            raise ValueError(f"{locale}: missing probes")
    return data, labels, training, rows


def predict(data, labels, training, rows):
    import numpy as np
    from sklearn.ensemble import HistGradientBoostingClassifier

    x, y, train = map(np.asarray, (data, labels, training))
    result = defaultdict(lambda: np.zeros(13, dtype=int))
    for code in sorted({locale[:2] for locale in LOCALES}):
        held = [r for r in rows if r[0][:2] == code]
        start, end = held[0][4], held[-1][5]
        mask = (train != "") & (train != code)
        predictions = []
        for width in (17, x.shape[1]):
            model = HistGradientBoostingClassifier(
                max_iter=80,
                max_leaf_nodes=15,
                l2_regularization=2,
                early_stopping=False,
                random_state=0,
            )
            model.fit(x[mask, :width], y[mask])
            predictions.append(model.decision_function(x[start:end, :width]))
        for locale, kind, n, target, a, b, reference in held:
            counts = [1, *scores(target if target < n else -1)]
            for pred in predictions:
                ranked = np.argsort(
                    -pred[a - start : b - start], kind="stable"
                ).tolist()
                counts.extend(scores(ranked.index(target) if target >= 0 else -1))
            result[locale, kind] += counts
            if reference:
                result[locale, "reference"] += counts
    return result


def compare(root, locale, n):
    base = root / "core/reference" / locale
    cases = base.with_suffix(".cases").read_text().splitlines()
    if (
        len(cases) != n
        or cases
        != (root / "core/input" / f"{locale}.cases").read_text().splitlines()[:n]
    ):
        raise ValueError("unpaired input")
    for engine in ("hunspell", "lucene"):
        lines = base.with_suffix("." + engine).read_text().splitlines()
        if len(lines) != n:
            raise ValueError("missing reference outputs")
        yield from metrics(
            (case.split("\t")[1], line.split("\t")) for case, line in zip(cases, lines)
        )
        yield lines.count("#timeout")


if __name__ == "__main__":
    root = Path(sys.argv[1])
    for (locale, kind), counts in sorted(predict(*load(root)).items()):
        refs = list(compare(root, locale, counts[0])) if kind == "reference" else []
        print(locale, kind, *counts, *refs)
