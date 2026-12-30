"""Evaluate a second search against fixed core models and paired inputs."""

import json
import sys
from collections import defaultdict
from pathlib import Path

from catalog_transfer import scores
from core_inputs import LOCALES
from core_ranking import classifier, load


def portuguese_priority(typo, word, winner):
    """Prefer a silent consonant deletion or a single vowel change in an infinitive."""
    if len(typo) == len(word) + 1 and any(
        typo[i : i + 2] in {"ct", "pt", "cç", "pç"} and typo[:i] + typo[i + 1 :] == word
        for i in range(len(typo) - 1)
    ):
        return True
    changes = [(a, b) for a, b in zip(typo, word) if a != b]
    return (
        len(word) == len(typo)
        and len(winner) > len(word)
        and typo.endswith(("ar", "er", "ir"))
        and word.endswith(typo[-2:])
        and any(
            typo[i] != word[i] and typo[i + 1] in "aeiou" for i in range(len(typo) - 1)
        )
        and len(changes) == 1
        and all(c in "aeiou" for c in changes[0])
    )


def reorder(locale, typo, words, old, raw, n):
    ranked = sorted(range(old), key=lambda i: -raw[i])
    if (
        locale.startswith("pt_")
        and n
        and ranked[0] != 0
        and portuguese_priority(typo, words[0], words[ranked[0]])
    ):
        ranked.remove(0)
        ranked.insert(0, 0)
    extra = sorted(range(old, len(words)), key=lambda i: -raw[i])
    return ranked + extra


def evaluate(root):
    import numpy as np

    data, labels, training, _ = load(root)
    x, y, train = map(np.asarray, (data, labels, training))
    totals = defaultdict(lambda: np.zeros(13, dtype=int))
    for code in sorted({l[:2] for l in LOCALES}):
        rows = []
        vectors = []
        for locale in LOCALES:
            if locale[:2] != code:
                continue
            before = (root / "core/vectors" / locale).read_text().splitlines()
            after = (root / "core/recovery" / locale).read_text().splitlines()
            if len(before) != len(after):
                raise ValueError(f"{locale}: incomplete export")
            for base, line in zip(before, after):
                kind, n, target, features, old, typo, words = json.loads(line)
                original = json.loads(base)
                if (
                    original[:3] != [kind, n, target if target < old else -1]
                    or len(original[3]) != old
                    or not np.allclose(
                        original[3], features[:old], rtol=1e-12, atol=1e-12
                    )
                ):
                    raise ValueError(f"{locale}: changed baseline")
                features[:old] = original[3]
                if kind == "dev":
                    continue
                start = len(vectors)
                vectors.extend(v[:3] + v[4:] for v in features)
                rows.append((locale, kind, n, target, old, typo, words, start))
        mask = (train != "") & (train != code)
        model = classifier()
        model.fit(x[mask], y[mask])
        pred = model.decision_function(np.asarray(vectors))
        for locale, kind, n, target, old, typo, words, start in rows:
            raw = pred[start : start + len(words)]
            baseline = np.argsort(-raw[:old], kind="stable").tolist()
            ranked = reorder(locale, typo, words, old, raw, n)
            totals[locale, kind] += np.array(
                [
                    1,
                    *scores(target if target < n else -1),
                    *scores(baseline.index(target) if 0 <= target < old else -1),
                    *scores(ranked.index(target) if target >= 0 else -1),
                ]
            )
    for key, counts in sorted(totals.items()):
        print(*key, *counts)


if __name__ == "__main__":
    evaluate(Path(sys.argv[1]))
