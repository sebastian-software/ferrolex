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


def experiment(root, challenger=None, second=False, inflection=False, validation=None):
    import numpy as np

    extra = []
    extra_train = []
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
        if challenger and locale == "en_US":
            lines.extend(
                line
                for line in (
                    root / ("domain-test/vectors" if second else "choice-test/vectors")
                )
                .read_text()
                .splitlines()
                if json.loads(line)[0] == "fresh"
            )
        if inflection and locale in ("de_DE", "it_IT"):
            lines.extend(
                line
                for line in (root / "inflection" / locale).read_text().splitlines()
                if json.loads(line)[0] == "inflection"
            )
        if validation and locale in ("de_DE", "it_IT"):
            lines.extend(
                line
                for line in (
                    root
                    / ("reserve-run" if validation == "external" else validation)
                    / locale
                )
                .read_text()
                .splitlines()
                if json.loads(line)[0] == validation
            )
        for line in lines:
            kind, n, target, features, old, typo, words = json.loads(line)
            start = len(vectors)
            base_features = relative(typo, words, features, old)
            vectors.extend(base_features)
            if challenger:
                extra.extend(challenger(typo, words, base_features))
                eligible = (
                    kind in TRAIN | {"learner", "merlin", "github"}
                    and len(words) > 1
                    and target >= 0
                )
                extra_train.extend([locale[:2] if eligible else ""] * len(words))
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
    if challenger:
        extra, extra_train = map(np.asarray, (extra, extra_train))
    original, targets, groups, _ = load(root)
    original, targets, groups = map(np.asarray, (original, targets, groups))
    for code in sorted({l[:2] for l in LOCALES}):
        if (inflection or validation) and code not in ("de", "it"):
            continue
        if second and code != "en":
            continue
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
        if challenger:
            other = (extra_train != "") & (extra_train != code)
            model = classifier()
            model.fit(extra[other], y[other])
            candidate = model.decision_function(extra[start:end])
        for locale, kind, n, target, old, typo, words, pos in held:
            if inflection and kind != "inflection":
                continue
            if validation and kind != validation:
                continue
            if second and kind != "fresh":
                continue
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
                        *(
                            [candidate[pos - start : pos - start + len(words)].tolist()]
                            if challenger
                            else []
                        ),
                    ]
                )
            )


if __name__ == "__main__":
    experiment(Path(sys.argv[1]))
