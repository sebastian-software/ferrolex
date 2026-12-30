"""Prepare core language comparisons from frozen local data."""

import subprocess
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path

from learn_errors import edits

LOCALES = [
    "de_AT",
    "de_CH",
    "de_DE",
    "en_GB",
    "en_US",
    "es_ES",
    "fr_FR",
    "it_IT",
    "nl_NL",
    "pl_PL",
    "pt_BR",
    "pt_PT",
    "ru_RU",
    "sv_SE",
]


def rows(path):
    for line in path.read_text().splitlines():
        if line and not line.startswith("#"):
            yield line.split("\t")


def prepare(root, prior):
    folder = root / "core/input"
    folder.mkdir(exist_ok=True, parents=True)
    for locale in LOCALES:
        code = locale[:2]
        excluded = set()
        for suffix in ("cases", "dev.out", "devtest.out"):
            for path in (root / "bench39").glob(f"{code}*.{suffix}"):
                for r in rows(path):
                    excluded.update(w.casefold() for w in r[:2])
        for kind in ("office", "rules", "reserve"):
            for path in prior.glob(f"{code}*.{kind}.out"):
                for r in rows(path):
                    excluded.update(w.casefold() for w in r[1:3])
        for r in rows(root / "pilot.candidates"):
            if r[0] == locale:
                excluded.update(w.casefold() for w in r[1:3])
        groups = defaultdict(list)
        for src, path in [
            ("learner", root / "observed.tsv"),
            ("github", root / "core/github.tsv"),
        ]:
            changes = defaultdict(set)
            for lang, x, y in rows(path):
                if lang == locale or lang == code:
                    changes[x].add(y)
            for x, targets in sorted(changes.items()):
                if len(targets) != 1:
                    continue
                y = next(iter(targets))
                if x.casefold() in excluded or y.casefold() in excluded:
                    continue
                if src == "github" and len(list(edits(x, y))) > 2:
                    continue
                groups[src].append((x, y))
            for x, y in groups[src]:
                excluded.update([x.casefold(), y.casefold()])
        words = sorted({w for group in groups.values() for pair in group for w in pair})
        base = root / "all35" / locale
        result = subprocess.check_output(
            [
                root / "hunspell/check",
                "spell",
                base.with_suffix(".aff"),
                base.with_suffix(".dic"),
            ],
            input="".join(w + "\n" for w in words),
            text=True,
        ).splitlines()
        if len(result) != len(words):
            raise ValueError(locale)
        valid = dict(zip(words, result))
        cases = []
        for src, pairs in groups.items():
            selected = [(x, y) for x, y in pairs if valid[x] == "0" and valid[y] == "1"]
            selected.sort(key=lambda pair: sha256("\t".join(pair).encode()).digest())
            cases.extend((x, y, src) for x, y in selected[:500])
            print(locale, src, len(selected), flush=True)
        for kind in ("office", "rules", "reserve", "merlin"):
            path = (
                root / "pilot.candidates"
                if kind == "merlin"
                else prior / f"{locale}.{kind}.out"
            )
            if path.exists():
                cases.extend((r[1], r[2], kind) for r in rows(path) if r[0] == locale)
        for suffix, index in [("cases", slice(0, 2)), ("sources", slice(2, 3))]:
            (folder / f"{locale}.{suffix}").write_text(
                "".join("\t".join(r[index]) + "\n" for r in cases)
            )
        for kind in ("dev", "devtest"):
            (folder / f"{locale}.{kind}").touch()


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), Path(sys.argv[2]))
