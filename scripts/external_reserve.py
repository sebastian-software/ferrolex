"""Build a versioned external test reserve without scoring a ranker."""

import csv
import json
import re
import sys
import unicodedata
from collections import defaultdict
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

from catalog_study import accepted_words
from wiki_inputs import LANG, changes, seen_words, tokens


def verify(root):
    for line in (
        Path(__file__).with_name("reserve_sources.tsv").read_text().splitlines()
    ):
        digest, name, _ = line.split("\t")
        if sha256((root / name).read_bytes()).hexdigest() != digest:
            raise ValueError(f"Unexpected snapshot: {name}")


def aligned(lines):
    pairs = [line.split("\t") for line in lines if line.count("\t") == 1]
    return [x for x, _ in pairs if x != "^"], pairs


def records(root):
    with ZipFile(root / "litkey.zip") as archive:
        for path in sorted(archive.namelist()):
            if path.startswith("litkey-csv/") and path.endswith(".csv"):
                yield (
                    "litkey",
                    "de_DE",
                    *aligned(archive.read(path).decode("utf-8-sig").splitlines()),
                )
    with (root / "dys.csv").open(encoding="latin1") as f:
        for row in csv.DictReader(f, delimiter=";"):
            yield "dyslist", "de_DE", [], [(row["Error_Word"], row["Correct_Word"])]
    for line in (root / "valico.conllu").read_text().splitlines():
        if line.startswith("# text = "):
            text = tokens(line[9:])
        if line.startswith("# err = "):
            yield (
                "valico",
                "it_IT",
                text,
                re.findall(r"<i>([^<]*)</i><c>([^<]*)</c>", line),
            )
    for locale in LANG.values():
        for part in ("test", "train"):
            for block in (root / f"{locale[:2]}-{part}.norm").read_text().split("\n\n"):
                yield "multilex", locale, *aligned(block.splitlines())
    with (root / "reddit_multi_gec.csv").open() as f:
        for row in csv.DictReader(f):
            locale = LANG.get(row["language"])
            if locale and max(len(row["text"]), len(row["correction"])) <= 2000:
                a = tokens(row["text"])
                yield "reddit", locale, a, changes(a, tokens(row["correction"]))

    def sentences(part):
        lines = (root / f"{part}.txt").read_text(encoding="utf-8-sig").splitlines()
        result = dict(line.split("#", 1) for line in lines)
        if len(result) != len(lines):
            raise ValueError("Duplicate VALICO sentence")
        return result

    originals, corrected = sentences("LS"), sentences("TH")
    if originals.keys() != corrected.keys():
        raise ValueError("Unpaired VALICO sentences")
    for key, sentence in originals.items():
        a = tokens(sentence)
        yield "valico-silver", "it_IT", a, changes(a, tokens(corrected[key]))


def eligible(x, y):
    from rapidfuzz.distance import DamerauLevenshtein

    if not (
        x.isalpha()
        and y.isalpha()
        and min(len(x), len(y)) >= 3
        and max(len(x), len(y)) <= 24
    ):
        return False
    if (
        x.casefold() == y.casefold()
        or x.isupper()
        or y.isupper()
        or re.search(r"(.)\1\1", x.lower())
    ):
        return False
    return DamerauLevenshtein.distance(x.lower(), y.lower()) <= 2


def collect(records, seen):
    pairs = defaultdict(dict)
    for source, locale, words, edits in records:
        for x, y in edits:
            x, y = (unicodedata.normalize("NFC", w) for w in (x, y))
            if not eligible(x, y) or x.casefold() in seen or y.casefold() in seen:
                continue
            if words and words.count(x) != 1:
                continue
            pos = words.index(x) if words else 0
            doc = sha256(" ".join(words).encode()).hexdigest() if words else None
            pairs[source, locale, x.casefold()].setdefault(
                y, (x, y, doc, words[max(0, pos - 2) : pos], words[pos + 1 : pos + 3])
            )
    return pairs


def reserve(lines, blocked):
    # Recreate the 18-row visual audit per source before applying further exclusions.
    sample = sorted(lines, key=lambda line: sha256(line.encode()).digest())[:18]
    audit = [json.loads(line) for line in sample]
    words = blocked | {r[k].casefold() for r in audit for k in ("typo", "target")}
    docs = {r["document"] for r in audit if r["document"]}
    for line in lines:
        r = json.loads(line)
        if (
            r["document"] not in docs
            and not {r["typo"].casefold(), r["target"].casefold()} & words
        ):
            yield line


def build(root, words):
    verify(root)
    for folder, locales in [
        ("first-holdout", ["de_DE", "en_US"]),
        ("choice-test", ["en_US"]),
        ("domain-test", ["en_US"]),
        ("inflection", LANG.values()),
    ]:
        for locale in locales:
            if not (root / folder / "core/input" / f"{locale}.cases").stat().st_size:
                raise ValueError("Missing prior cases")
    seen = seen_words(root)
    blocked = set()
    for loc in LANG.values():
        tests = words / "languages" / loc / "tests/typos.tsv"
        blocked.update(
            w.casefold()
            for line in tests.read_text().splitlines()
            if not line.startswith("#")
            for w in line.split("\t")
        )
        path = root / "wiki/core/input" / f"{loc}.cases"
        seen.update(
            w.casefold()
            for line in path.read_text().splitlines()
            for w in line.split("\t")
        )
    groups = collect(records(root), seen)
    out = root / "external-reserve"
    out.mkdir(exist_ok=True)
    used = set()
    for source, locale in dict.fromkeys((s, l) for s, l, _ in groups):
        items = [
            next(iter(v.values()))
            for (s, l, _), v in groups.items()
            if (s, l) == (source, locale) and len(v) == 1
        ]
        valid = accepted_words(
            root, locale, sorted({w for x, y, *_ in items for w in (x, y)})
        )
        selected = sorted(
            (x, y, *rest)
            for x, y, *rest in items
            if x not in valid and y in valid and not {x.casefold(), y.casefold()} & used
        )
        used.update(w.casefold() for x, y, *_ in selected for w in (x, y))
        path = out / f"{source}-{locale}.jsonl"
        lines = [
            json.dumps(
                {
                    "source": source,
                    "locale": locale,
                    "typo": x,
                    "target": y,
                    "document": doc,
                    "left": left,
                    "right": right,
                },
                ensure_ascii=False,
            )
            + "\n"
            for x, y, doc, left, right in selected
        ]
        held = list(reserve(lines, blocked))
        if not held:
            raise ValueError(f"Empty reserve: {path.name}")
        path.write_text("".join(held), encoding="utf-8")
        print(
            path.name,
            len(held),
            len({json.loads(line)["target"].casefold() for line in held}),
            sha256(path.read_bytes()).hexdigest(),
            flush=True,
        )


if __name__ == "__main__":
    build(Path(sys.argv[1]), Path(sys.argv[2]))
