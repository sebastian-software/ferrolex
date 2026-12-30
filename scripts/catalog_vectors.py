"""Build local candidate features for cross-language ranking experiments."""

import json
import sys
import unicodedata
from collections import Counter
from pathlib import Path

from catalog_study import counts, expansion, features, units
from learn_errors import edits


def forms(word, alphabet):
    parts = units(word)
    for i in range(len(parts) + 1):
        for letter in alphabet:
            yield "".join((*parts[:i], letter, *parts[i:]))


def neighbors(freq):
    around = {}
    for word in freq:
        parts = ("", *units(word), "")
        for a, b, c in zip(parts, parts[1:], parts[2:]):
            if b[0].isalpha():
                around.setdefault((a, c), Counter())[b] += 1
    return {
        key: [w for w, _ in counts.most_common(24)] for key, counts in around.items()
    }


def restore(word, around, marks):
    parts = units(word)
    for i in range(len(parts) + 1):
        key = (parts[i - 1] if i else "", parts[i] if i < len(parts) else "")
        for c in around.get(key, ()):
            yield "".join((*parts[:i], c, *parts[i:]))
        if i < len(parts):
            for c in marks.get(parts[i], ()):
                yield "".join((*parts[:i], c, *parts[i + 1 :]))


def vietnamese_key(word):
    value = unicodedata.normalize("NFD", word.lower()).replace("\u0309", "\u0303")
    if value.startswith("x"):
        return "s" + value[1:]
    if value.startswith("gi"):
        return "d" + value[2:]
    return value


def fold(word):
    return "".join(
        c
        for c in unicodedata.normalize("NFD", word.lower())
        if not unicodedata.combining(c)
    )


def vector(typo, item, original, size):
    word, rank, freq, evidence, _, inverse = item
    changes = list(edits(word, typo))
    return [
        rank,
        freq,
        evidence,
        0,
        inverse,
        len(changes),
        len(word) - len(typo),
        len(typo),
        size,
        original,
        word[:1].isupper() == typo[:1].isupper(),
        word[-1:] == typo[-1:],
        word[:1] == typo[:1],
        fold(word) == fold(typo),
        " " in word,
        "-" in word,
        word.isalpha(),
        word.isupper(),
    ]


def prepare(root, prior, tables, locale, core=False, recover=False):
    groups = {}
    for kind in ("dev", "devtest", "cases"):
        path = root / "bench39" / f"{locale}.{kind}.out"
        groups[kind] = [r.split("\t") for r in path.read_text().splitlines()]
    if sum(r[4] != "Complete" for r in groups["dev"]) > len(groups["dev"]) / 10:
        # Keep the insertion search bounded for expensive compound dictionaries.
        sparse_limit = -1
    else:
        sparse_limit = 2
    if core:
        from core_features import Evidence, initials

        directory = root / "core/input"
        sources = (directory / f"{locale}.sources").read_text().splitlines()
        probes = (directory / f"{locale}.cases.out").read_text().splitlines()
        if len(probes) != len(sources):
            raise ValueError(f"{locale}: missing reference probes")
        for source, line in zip(sources, probes):
            if line.split("\t")[4] in ("AcceptedInput", "RejectedTarget"):
                continue
            groups.setdefault(source, []).append(line.split("\t"))
    for kind in () if core else ("office", "rules", "reserve", "merlin"):
        path = prior / f"{locale}.{kind}.out"
        if kind == "merlin":
            path = root / "pilot.candidates"
        if path.exists():
            rows = [
                r.split("\t")
                for r in path.read_text().splitlines()
                if r.startswith(locale + "\t")
            ]
            if rows:
                groups[kind] = [[r[1], r[2], "", "", "", *r[3::3]] for r in rows]
    freq, pairs = counts(root, tables, locale[:2])
    if core:
        evidence = Evidence(locale[:2], freq)
    inputs = {r[0] for rows in groups.values() for r in rows}
    sparse = {
        r[0] for rows in groups.values() for r in rows if len(r) <= 5 + sparse_limit
    }
    letters = Counter(c for word in freq for c in units(word) if c[0].isalpha())
    alphabet = sorted(letters, key=lambda c: (-letters[c], c))[:32]
    around = (
        neighbors(freq)
        if core or locale in {"ko_KR", "ar", "bn_BD", "hi_IN", "et_EE"}
        else {}
    )
    marks = {}
    for c in letters:
        if fold(c) != c:
            marks.setdefault(fold(c), set()).add(c)

    def extend(typo, choices):
        if around:
            choices.update(restore(typo, around, marks))
        if typo in sparse:
            choices.update(forms(typo, alphabet))
        if core:
            choices.update(list(initials(typo, choices, alphabet, freq)))
        if typo[:1].isupper() or locale.startswith("de"):
            choices.update(w.capitalize() for w in list(choices))

    accepted, candidates = expansion(root, locale, freq, inputs, extend)
    if recover:
        from core_recovery import recovery
        from rapidfuzz.distance import DamerauLevenshtein

        recovered = recovery(root, locale, groups, freq)
    errors = Counter()
    for kind, rows in groups.items():
        for row in rows:
            typo, target, _, _, _, *plain = row
            extra = sorted(
                (candidates[typo] & accepted).difference(plain),
                key=lambda w: (-freq[w.lower()], w),
            )[:16]
            previous = len(plain) + len(extra)
            if recover:
                choices = recovered[typo, tuple(plain)].difference(extra)
                extra.extend(
                    sorted(
                        choices,
                        key=lambda w: (
                            DamerauLevenshtein.distance(fold(w), fold(typo)),
                            -freq[w.lower()],
                            w,
                        ),
                    )[:12]
                )
            items = features(row, extra, freq, pairs, errors)
            vectors = [
                vector(typo, item, i < len(plain), len(plain))
                for i, item in enumerate(items)
            ]
            if core:
                for vec, item in zip(vectors, items):
                    vec.extend(evidence(typo, item[0]))
            if locale == "vi_VN":
                for vec, item in zip(vectors, items):
                    vec[3] = int(vietnamese_key(typo) == vietnamese_key(item[0]))
            words = plain + extra
            print(
                json.dumps(
                    [
                        kind,
                        len(plain),
                        words.index(target) if target in words else -1,
                        vectors,
                        *([previous, typo, words] if recover else []),
                    ]
                )
            )


if __name__ == "__main__":
    prepare(
        *(Path(a) for a in sys.argv[1:4]),
        sys.argv[4],
        core=sys.argv[5:] in (["--core"], ["--recover"]),
        recover=sys.argv[5:] == ["--recover"],
    )
