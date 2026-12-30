"""Reserve new US English spelling edits outside all earlier English samples."""

import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path

from catalog_study import accepted_words
from core_inputs import rows
from learn_errors import edits


def prepare(root, second=False):
    folder = root / ("domain-test" if second else "choice-test")
    inputs = folder / "core/input"
    inputs.mkdir(parents=True)
    for name in ("all35", "bench39", "ud39", "wf39", "hunspell"):
        (folder / name).symlink_to((root / name).resolve(), target_is_directory=True)
    excluded = set()
    for locale in ("en_US", "en_GB"):
        for path in [
            root / "core/input" / f"{locale}.cases",
            *(
                root / "bench39" / f"{locale}.{kind}.out"
                for kind in ("dev", "devtest", "cases")
            ),
        ]:
            for pair in rows(path):
                excluded.update(w.casefold() for w in pair[:2])
    for lang, x, y in rows(root / "observed.tsv"):
        if lang == "en_US":
            excluded.update([x.casefold(), y.casefold()])
    if second:
        for x, y in rows(root / "choice-test/core/input/en_US.cases"):
            excluded.update([x.casefold(), y.casefold()])
    pairs = defaultdict(set)
    for code, x, y in rows(root / "core/github.tsv"):
        if code == "en":
            pairs[x].add(y)
    eligible = [
        (x, y)
        for x, targets in pairs.items()
        if len(targets) == 1
        for y in targets
        if x.casefold() not in excluded
        and y.casefold() not in excluded
        and len(list(edits(x, y))) <= 2
    ]
    valid = accepted_words(
        root, "en_US", sorted({w for pair in eligible for w in pair})
    )
    ordered = sorted(
        ((x, y) for x, y in eligible if x not in valid and y in valid),
        key=lambda p: sha256("\t".join(p).encode()).digest(),
    )
    selected = ordered[:2000]
    if second:
        seen = {w.casefold() for pair in selected for w in pair}
        final = [
            (x, y)
            for x, y in ordered[2000:]
            if x.casefold() not in seen and y.casefold() not in seen
        ]
        if not final:
            raise ValueError("Incomplete final sample")
        (folder / "final.txt").write_text("".join(x + "\n" for x, y in final))
    if len(selected) != 2000:
        raise ValueError("Incomplete reserve")
    if second:
        selected.extend(final)
    (inputs / "en_US.cases").write_text("".join(f"{x}\t{y}\n" for x, y in selected))
    (inputs / "en_US.sources").write_text("fresh\n" * len(selected))
    for k in ("dev", "devtest"):
        (inputs / f"en_US.{k}").touch()


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), second=sys.argv[2:] == ["--second"])
