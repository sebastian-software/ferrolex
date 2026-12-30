"""Offline candidate and ranking experiments. Never use these lists for serving."""

import subprocess
import sys
import unicodedata
from collections import Counter, defaultdict
from itertools import product
from math import log2
from pathlib import Path

from learn_errors import edits


def units(word):
    parts = []
    for c in word:
        if parts and unicodedata.category(c).startswith("M"):
            parts[-1] += c
        else:
            parts.append(c)
    return tuple(parts)


def inverses(word):
    """Undo one adjacent swap or repeated unit without a frequency lookup."""
    parts = units(word)
    for i in range(1, len(parts)):
        if parts[i] == parts[i - 1]:
            yield "".join(parts[:i] + parts[i + 1 :]), 2
        else:
            yield "".join(parts[: i - 1] + (parts[i], parts[i - 1]) + parts[i + 1 :]), 1


def signatures(word):
    parts = units(word)
    yield parts
    for i in range(len(parts)):
        yield parts[:i] + parts[i + 1 :]


def nearby(a, b):
    a, b = units(a), units(b)
    if len(a) < len(b):
        a, b = b, a
    if len(a) != len(b):
        return len(a) == len(b) + 1 and any(
            a[:i] + a[i + 1 :] == b for i in range(len(a))
        )
    mismatch = [i for i, pair in enumerate(zip(a, b)) if pair[0] != pair[1]]
    if len(mismatch) == 1:
        return True
    if len(mismatch) != 2:
        return False
    i, j = mismatch
    return i + 1 == j and a[i : j + 1] == b[i : j + 1][::-1]


def counts(root, tables, code):
    freq, pairs = Counter(), Counter()
    for kind in ("freq", "pairs"):
        with (tables / f"{code}.{kind}.tsv").open(encoding="utf-8") as file:
            for line in file:
                if not line.startswith("#"):
                    *keys, n = line.split("\t")
                    if kind == "freq":
                        freq[keys[0]] = int(n)
                    else:
                        pairs[tuple(keys)] = int(n)
    ud = root / "ud39" / f"{code}.conllu"
    if ud.exists():
        last = ""
        for line in ud.read_text(encoding="utf-8").splitlines():
            fields = line.split("\t")
            if not fields[0].isdigit():
                last = ""
                continue
            word = fields[1].lower()
            freq[word] += 1
            if last:
                pairs[last, word] += 1
            last = word
    wf = root / "wf39" / f"{code}.txt"
    if wf.exists():
        for rank, word in enumerate(wf.read_text(encoding="utf-8").splitlines(), 1):
            freq[unicodedata.normalize("NFC", word)] += 50000 // rank
    return freq, pairs


def expansion(root, locale, frequency, inputs, extend=None):
    # Look up only signatures actually needed in this run. No target information.
    index = defaultdict(set)
    for typo in inputs:
        for key in signatures(typo):
            index[key].add(typo)
    matches = defaultdict(set)
    for typo in inputs:
        matches[typo].update(w for w, _ in inverses(typo))
    for word in frequency:
        if not 3 <= len(word) <= 12 or not all(
            c.isalpha() or unicodedata.category(c).startswith("M") for c in word
        ):
            continue
        for key in signatures(word):
            for typo in index.get(key, ()):
                if nearby(typo, word):
                    matches[typo].add(word)
    if extend is not None:
        for typo in inputs:
            extend(typo, matches[typo])
    proposed = sorted(set().union(*matches.values()))
    return accepted_words(root, locale, proposed), matches


def accepted_words(root, locale, proposed):
    path = root / "all35" / locale
    result = subprocess.run(
        [
            root / "hunspell/check",
            "spell",
            path.with_suffix(".aff"),
            path.with_suffix(".dic"),
        ],
        input="".join(w + "\n" for w in proposed),
        encoding="utf-8",
        stdout=subprocess.PIPE,
        check=True,
    )
    flags = result.stdout.splitlines()
    if len(flags) != len(proposed):
        raise ValueError(f"{locale}: bad native result count")
    return {word for word, flag in zip(proposed, flags) if flag == "1"}


def features(row, extra, frequency, pairs, errors):
    typo, _, left, right, _, *original = row
    words = original + extra
    result = []
    undo = dict(inverses(typo))
    for i, word in enumerate(words):
        key = word.lower()
        count = frequency[key]
        evidence = pairs[left.lower(), key] + pairs[key, right.lower()]
        changes = list(edits(key, typo.lower()))
        prior = sum(log2(1 + errors[e]) for e in changes) / max(1, len(changes))
        result.append(
            (
                word,
                1 / (1 + i),
                log2(1 + count),
                log2(1 + evidence * 10 / (10 + count)),
                prior - 3 * len(changes),
                undo.get(word, 0),
            )
        )
    return result


def order(items, setting):
    freq, context, error, reverse = setting
    return [
        word
        for word, *_ in sorted(
            items,
            key=lambda x: (
                -(
                    8 * x[1]
                    + freq * x[2]
                    + context * x[3]
                    + error * x[4]
                    + reverse * x[5]
                )
            ),
        )
    ]


def metrics(pairs):
    totals = [0, 0, 0, 0]
    for target, words in pairs:
        if target in words:
            pos = words.index(target)
            for i, k in enumerate((1, 3, 10, len(words))):
                totals[i] += pos < k
    return totals


def additions(row, candidates, accepted, freq):
    return sorted(
        (candidates[row[0]] & accepted).difference(row[5:]),
        key=lambda word: (-freq[word], word),
    )[:8]


def run(root, tables, locale):
    base = root / "bench39"
    groups = {}
    for split in ("dev", "devtest", "cases"):
        data = (base / f"{locale}.{split}.out").read_text(encoding="utf-8")
        groups[split] = [line.split("\t") for line in data.splitlines()]
        if not groups[split]:
            raise ValueError(f"empty {locale} {split}")
    freq, pairs = counts(root, tables, locale[:2])
    inputs = {r[0] for rows in groups.values() for r in rows}
    accepted, candidates = expansion(root, locale, freq, inputs)
    errors = Counter(
        change for typo, word, *_ in groups["dev"] for change in edits(word, typo)
    )
    settings = list(product((0, 0.5, 1), (0, 1, 2), (0, 0.5, 1), (0, 3, 6)))
    for split, rows in groups.items():
        data = []
        for row in rows:
            extra = additions(row, candidates, accepted, freq)
            data.append(
                (row[1], features(row, extra, freq, pairs, errors), len(row) - 5)
            )

        def score(setting, expand=True, data=data):
            return metrics(
                (t, order(items if expand else items[:n], setting))
                for t, items, n in data
            )

        if split == "dev":
            best = max(settings, key=lambda s: score(s)[:3])
            continue
        plain = metrics((r[1], r[5:]) for r in rows)
        expanded = score(best)
        print(
            locale,
            split,
            len(rows),
            sum(r[4] != "Complete" for r in rows),
            *plain,
            *score(best, False),
            *expanded,
            *best,
            *score((best[0], 0, best[2], best[3])),
        )
        if split == "cases":
            for name in ("hunspell", "lucene"):
                results = (
                    (base / f"{locale}.{name}").read_text(encoding="utf-8").splitlines()
                )
                if len(results) != len(rows):
                    raise ValueError(f"{name} row mismatch")
                print(
                    locale,
                    name,
                    len(results),
                    results.count("#timeout"),
                    *metrics(
                        (r[1], line.split("\t")) for r, line in zip(rows, results)
                    ),
                )


if __name__ == "__main__":
    run(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
