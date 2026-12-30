"""Extract only unambiguous original neighbors. Never read a correction to select context."""

import json
import re
import sys
import unicodedata
from collections import defaultdict
from pathlib import Path
from xml.etree import ElementTree
from zipfile import ZipFile


def github_documents(root):
    import pyarrow.parquet as pq

    lines = pq.read_table(root / "core/github.parquet", columns=["text"]).column("text")
    for line in sorted(set(lines.to_pylist()) - {None}):
        if line and len(line) <= 500:
            yield (
                "github",
                [re.findall(r"\w+|[^\s\w]", unicodedata.normalize("NFC", line))],
            )


def learner_documents(root):
    with ZipFile(root / "merlin.zip") as archive:
        for locale, name in (("de_DE", "german"), ("it_IT", "italian")):
            for path in archive.namelist():
                if f"/{name}/" not in path or not path.endswith(".exb"):
                    continue
                xml = archive.read(path).replace(b">&</event>", b">&amp;</event>")
                yield (
                    locale,
                    [
                        [e.text or "" for e in tier.findall("event")]
                        for tier in ElementTree.fromstring(xml).iter("tier")
                        if tier.get("category") == "tok"
                    ],
                )


def documents(root):
    yield from github_documents(root)
    yield from learner_documents(root)


def collect(tokens, wanted, found):
    for i, word in enumerate(tokens):
        if word in wanted:
            left = tokens[i - 1] if i else ""
            right = tokens[i + 1] if i + 1 < len(tokens) else ""
            found[word].add(
                (
                    left.lower() if left.isalpha() else "",
                    right.lower() if right.isalpha() else "",
                )
            )


def prepare(root, fresh=False, second=False):

    sources = defaultdict(set)
    for path in sorted((root / "core/recovery").iterdir()):
        for line in path.read_text().splitlines():
            kind, _, _, _, _, typo, _ = json.loads(line)
            if kind == "github":
                sources["github"].add(typo)
            elif kind in ("merlin", "learner") and path.name in ("de_DE", "it_IT"):
                sources[path.name].add(typo)
    for line in (
        (root / "first-holdout/core/input/de_DE.cases").read_text().splitlines()
    ):
        sources["de_DE"].add(line.split("\t")[0])
    if fresh:
        for line in (
            (
                root
                / ("domain-test" if second else "choice-test")
                / "core/input/en_US.cases"
            )
            .read_text()
            .splitlines()
        ):
            sources["github"].add(line.split("\t")[0])
    found = defaultdict(lambda: defaultdict(set))
    for source, sequences in documents(root):
        for tokens in sequences:
            collect(tokens, sources[source], found[source])
    for key, items in found.items():
        for typo, pairs in items.items():
            if len(pairs) == 1:
                print(json.dumps([key, typo, *next(iter(pairs))]))


if __name__ == "__main__":
    prepare(
        Path(sys.argv[1]),
        fresh=sys.argv[2:] in (["--fresh"], ["--second"]),
        second=sys.argv[2:] == ["--second"],
    )
