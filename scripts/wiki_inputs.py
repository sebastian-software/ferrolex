"""Freeze external WikiEdits pairs before scoring either ranking."""

import json
import re
import sys
import unicodedata
from collections import defaultdict
from difflib import SequenceMatcher
from hashlib import sha256
from pathlib import Path

from catalog_study import accepted_words
from core_inputs import LOCALES, rows

DIGEST = "eddfa760c48d4c248709a6e7e842eb87d1fee426956c50baf4c56912be10029b"
LANG = {"german": "de_DE", "italian": "it_IT"}


def tokens(text):
    return re.findall(r"\w+|[^\s\w]", unicodedata.normalize("NFC", text))


def changes(a, b):
    for tag, i, j, k, l in SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if tag == "replace" and j - i == l - k == 1:
            x, y = a[i], b[k]
            if x.isalpha() and y.isalpha() and x.casefold() != y.casefold():
                yield x, y


def seen_words(root):
    seen = set()
    for locale in LOCALES:
        for path in [
            root / "core/input" / f"{locale}.cases",
            *(
                root / "bench39" / f"{locale}.{kind}.out"
                for kind in ("dev", "devtest", "cases")
            ),
        ]:
            seen.update(w.casefold() for row in rows(path) for w in row[:2])
    for name in ("pilot.candidates", "observed.tsv"):
        seen.update(w.casefold() for row in rows(root / name) for w in row[1:3])
    for folder in ("first-holdout", "choice-test", "domain-test", "inflection"):
        for path in (root / folder / "core/input").glob("*.cases"):
            seen.update(w.casefold() for row in rows(path) for w in row[:2])
    return seen


def prepare(root):
    import pyarrow.parquet as pq

    path = root / "wikiedits.parquet"
    if sha256(path.read_bytes()).hexdigest() != DIGEST:
        raise ValueError("Unexpected WikiEdits snapshot")
    folder = root / "wiki"
    inputs = folder / "core/input"
    inputs.mkdir(parents=True)
    for name in ("all35", "bench39", "ud39", "wf39", "hunspell"):
        (folder / name).symlink_to((root / name).resolve(), target_is_directory=True)
    seen = seen_words(root)
    pairs = defaultdict(set)
    originals = set()
    for r in pq.read_table(path).to_pylist():
        loc = LANG.get(r["language"])
        if not loc or not r["text"] or not r["correction"]:
            continue
        a = tokens(r["text"])
        originals.add((loc, tuple(a)))
        for x, y in changes(a, tokens(r["correction"])):
            pairs[loc, x].add(y)
    with (folder / "originals.jsonl").open("w") as out:
        for loc, a in sorted(originals):
            print(json.dumps([loc, [a]]), file=out)
    for locale in LANG.values():
        eligible = sorted(
            (x, y)
            for (loc, x), targets in pairs.items()
            if loc == locale and len(targets) == 1
            for y in targets
            if x.casefold() not in seen and y.casefold() not in seen
        )
        valid = accepted_words(
            root, locale, sorted({w for pair in eligible for w in pair})
        )
        selected = [(x, y) for x, y in eligible if x not in valid and y in valid]
        print(locale, len(eligible), len(selected), file=sys.stderr)
        if not selected:
            raise ValueError("Empty sample")
        (inputs / f"{locale}.cases").write_text(
            "".join(f"{x}\t{y}\n" for x, y in selected)
        )
        (inputs / f"{locale}.sources").write_text("wiki\n" * len(selected))
        for k in ("dev", "devtest"):
            (inputs / f"{locale}.{k}").touch()


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
