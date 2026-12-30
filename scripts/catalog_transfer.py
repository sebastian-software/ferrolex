"""Evaluate language-disjoint ranking models on local feature exports."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path


def partitions(locales):
    codes = sorted({locale[:2] for locale in locales})
    return {locale: codes.index(locale[:2]) % 5 for locale in locales}


def scores(place):
    return [int(0 <= place < k) for k in (1, 3, 10)] + [int(place >= 0)]


def validate(folds, rows):
    counts = Counter((locale, kind) for _, locale, kind, *_ in rows)
    if len(folds) != 39 or any(counts[locale, "devtest"] != 1000 for locale in folds):
        raise ValueError("Incomplete catalog exports")
    expected = {
        "cases": 1827,
        "office": 4321,
        "rules": 2492,
        "reserve": 2896,
        "merlin": 3599,
    }
    for kind, size in expected.items():
        if sum(counts[locale, kind] for locale in folds) != size:
            raise ValueError(f"Unexpected {kind} sample count")


def run(directory):
    import numpy as np
    from sklearn.ensemble import HistGradientBoostingClassifier

    folds = partitions(sorted(p.name for p in directory.iterdir()))
    rows = []
    vectors = []
    labels = []
    bonuses = []
    training = []
    for locale, fold in folds.items():
        for line in (directory / locale).read_text().splitlines():
            kind, n, target, features = json.loads(line)
            start = len(vectors)
            for i, vec in enumerate(features):
                # The Vietnamese adjustment is applied after prediction.
                bonuses.append(vec[3])
                vectors.append(vec[:3] + vec[4:])
                labels.append(i == target)
                training.append(
                    fold
                    if kind != "devtest" and target >= 0 and len(features) > 1
                    else -1
                )
            if kind != "dev":
                rows.append((fold, locale, kind, n, target, start, len(vectors)))
    validate(folds, rows)
    x, y, train = map(np.asarray, (vectors, labels, training))
    totals = defaultdict(lambda: np.zeros(17, dtype=int))
    for fold in sorted(set(folds.values())):
        mask = (train >= 0) & (train != fold)
        model = HistGradientBoostingClassifier(
            max_iter=80,
            max_leaf_nodes=15,
            l2_regularization=2,
            early_stopping=False,
            random_state=0,
        )
        model.fit(x[mask], y[mask])
        pred = model.decision_function(x) + np.asarray(bonuses) * 4
        isolated = x.copy()
        isolated[:, 2] = 0  # Remove only measured adjacent-word evidence.
        alone = model.decision_function(isolated) + np.asarray(bonuses) * 4
        for group, locale, kind, n, target, start, end in rows:
            if group != fold:
                continue
            ranked = np.argsort(-pred[start:end], kind="stable").tolist()
            standalone = np.argsort(-alone[start:end], kind="stable").tolist()
            base = target if target < n else -1
            limited = [i for i in ranked if i < n]
            totals[locale, kind] += np.array(
                [
                    1,
                    *scores(base),
                    *scores(limited.index(target) if base >= 0 else -1),
                    *scores(ranked.index(target) if target >= 0 else -1),
                    *scores(standalone.index(target) if target >= 0 else -1),
                ]
            )
    for key, counts in sorted(totals.items()):
        print(*key, *counts)


if __name__ == "__main__":
    run(Path(sys.argv[1]))
