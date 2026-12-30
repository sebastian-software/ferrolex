"""Prepare disjoint TOEFL and German MERLIN samples for the first-choice study."""

import sys
from pathlib import Path

from core_inputs import LOCALES, rows


def prepare(root):
    hold = root / "first-holdout"
    folder = hold / "core/input"
    folder.mkdir(parents=True)
    for name in ("all35", "bench39", "ud39", "wf39", "hunspell"):
        (hold / name).symlink_to((root / name).resolve(), target_is_directory=True)
    for locale in ("en_US", "de_DE"):
        excluded = set()
        for other in LOCALES:
            if other[:2] != locale[:2]:
                continue
            for path in [
                root / "core/input" / f"{other}.cases",
                *(
                    root / "bench39" / f"{other}.{kind}.out"
                    for kind in ("dev", "devtest", "cases")
                ),
            ]:
                for row in rows(path):
                    excluded.update(w.casefold() for w in row[:2])
        selected = [
            (a, b)
            for lang, a, b in rows(root / "observed.tsv")
            if lang == locale
            and a.casefold() not in excluded
            and b.casefold() not in excluded
        ]
        (folder / f"{locale}.cases").write_text(
            "".join(f"{a}\t{b}\n" for a, b in selected)
        )
        (folder / f"{locale}.sources").write_text("holdout\n" * len(selected))
        for kind in ("dev", "devtest"):
            (folder / f"{locale}.{kind}").touch()


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
