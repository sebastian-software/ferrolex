"""Extract local single-word edit candidates from the GitHub typo corpus."""

import re
import sys
import unicodedata
from hashlib import sha256
from importlib.metadata import version
from pathlib import Path


def single(before, after):
    a, b = [
        re.findall(r"\w+|[^\w]+", unicodedata.normalize("NFC", s))
        for s in (before, after)
    ]
    if len(a) != len(b) or len(a) < 13:
        return
    changes = [(x, y) for x, y in zip(a, b) if x != y]
    if len(changes) != 1:
        return
    x, y = changes[0]
    if not (
        x.isalpha()
        and y.isalpha()
        and x.islower()
        and y.islower()
        and 3 <= len(x) <= 18
        and abs(len(x) - len(y)) <= 2
    ):
        return
    if sum(w.isalpha() for w in a) < 7 or re.search(r"[{}<>=_/\\]", before):
        return
    return x, y


def extract(path):
    import pyarrow.parquet as pq
    from lingua import LanguageDetectorBuilder

    print(version("lingua-language-detector"), version("pyarrow"), file=sys.stderr)
    if (
        sha256(path.read_bytes()).hexdigest()
        != "4ff2fccd363f519a11447e079513b4c51b6275a6a17b6b483f81e078c6f0a9fe"
    ):
        raise ValueError("unexpected corpus")
    detector = (
        LanguageDetectorBuilder.from_all_languages()
        .with_low_accuracy_mode()
        .with_minimum_relative_distance(0.25)
        .build()
    )
    for r in pq.read_table(path).to_pylist():
        before, after = r["text"], r["correction"]
        if not before or not after or max(len(before), len(after)) > 500:
            continue
        change = single(before, after)
        if change:
            language = detector.detect_language_of(after)
            if language:
                code = language.iso_code_639_1.name.lower()
                if code in ["de", "en", "es", "fr", "it", "nl", "pl", "pt", "ru", "sv"]:
                    print(code, *change, sep="\t")


if __name__ == "__main__":
    extract(Path(sys.argv[1]))
