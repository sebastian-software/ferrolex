"""Cross-language first-choice experiments on the frozen recovery pools."""

import json
import sys
from pathlib import Path

from catalog_vectors import fold
from core_inputs import LOCALES
from core_ranking import TRAIN, classifier, load


def relative(typo, words, features, old):
    if not words:
        return []
    # Compare each spelling with the strongest evidence in the same list.
    columns = (1, 2, 4, 5, 18, 19)
    maxima = [max(row[j] for row in features) for j in columns]
    return [
        v[:3]
        + v[4:]
        + [
            i >= old,
            word.islower(),
            typo.isupper(),
            typo.istitle(),
            len(words),
            len(word),
            fold(typo) == word.lower(),
            word.lower() in words and word.lower() != word,
            *[v[j] - m for j, m in zip(columns, maxima)],
        ]
        for i, (word, v) in enumerate(zip(words, features))
    ]


def experiment(root):
    import numpy as np

    rows = []
    vectors = []
    labels = []
    training = []
    for locale in LOCALES:
        lines = (root / "core/recovery" / locale).read_text().splitlines()
        if locale in ("en_US", "de_DE"):
            lines.extend(
                line
                for line in (root / "first-holdout/core/recovery" / locale)
                .read_text()
                .splitlines()
                if json.loads(line)[0] == "holdout"
            )
        for line in lines:
            kind, n, target, features, old, typo, words = json.loads(line)
            start = len(vectors)
            vectors.extend(relative(typo, words, features, old))
            for i in range(len(words)):
                labels.append(i == target)
                training.append(
                    locale[:2]
                    if kind in TRAIN and len(words) > 1 and target >= 0
                    else ""
                )
            if kind != "dev":
                rows.append((locale, kind, n, target, old, typo, words, start))
    x, y, train = map(np.asarray, (vectors, labels, training))
    original, targets, groups, _ = load(root)
    original, targets, groups = map(np.asarray, (original, targets, groups))
    for code in sorted({l[:2] for l in LOCALES}):
        mask = (train != "") & (train != code)
        held = [r for r in rows if r[0][:2] == code]
        start = held[0][-1]
        end = held[-1][-1] + len(held[-1][-2])
        model = classifier()
        model.fit(x[mask], y[mask])
        pred = model.decision_function(x[start:end])
        baseline = classifier()
        known = (groups != "") & (groups != code)
        baseline.fit(original[known], targets[known])
        raw = baseline.decision_function(x[start:end, : original.shape[1]])
        for locale, kind, n, target, old, typo, words, pos in held:
            print(
                json.dumps(
                    [
                        locale,
                        kind,
                        n,
                        target,
                        old,
                        typo,
                        words,
                        raw[pos - start : pos - start + len(words)].tolist(),
                        pred[pos - start : pos - start + len(words)].tolist(),
                    ]
                )
            )


if __name__ == "__main__":
    experiment(Path(sys.argv[1]))
