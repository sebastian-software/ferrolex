"""Cross-fit a challenger using error shapes and other languages' observed pairs."""

import sys
from pathlib import Path

from catalog_vectors import fold
from first_choice import experiment


def shape(x):
    return "".join(c for i, c in enumerate(x) if not i or x[i - 1] != c)


def enriched(typo, words, base_features):
    from rapidfuzz.distance import DamerauLevenshtein as distance

    a = fold(typo)
    result = []
    for w, row in zip(words, base_features):
        b = fold(w)
        d = distance.distance(a, b)
        result.append(
            row
            + [
                d,
                d / max(1, len(a), len(b)),
                distance.distance(shape(a), shape(b)),
                a[:1] == b[:1],
                a[-1:] == b[-1:],
                a[:2] == b[:2],
                a[-2:] == b[-2:],
                w.istitle(),
                typo.islower(),
                w.islower() == typo.islower(),
                len(w) == len(typo),
                sum(c != v for c, v in zip(a, b)),
                b in a,
                a in b,
            ]
        )
    return result


if __name__ == "__main__":
    experiment(
        Path(sys.argv[1]),
        challenger=enriched,
        second=sys.argv[2:] == ["--second"],
        inflection=sys.argv[2:] == ["--inflection"],
    )
