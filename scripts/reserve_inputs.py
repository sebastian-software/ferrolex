"""Verify frozen holdout bytes before creating any probes."""

import json
import sys
from hashlib import sha256
from pathlib import Path

from wiki_inputs import LANG


def load_cases(root):
    data = {}
    for line in (
        Path(__file__).with_name("reserve_expected.txt").read_text().splitlines()
    ):
        name, n, _, digest = line.split()
        raw = (root / "external-reserve" / name).read_bytes()
        if sha256(raw).hexdigest() != digest or len(raw.splitlines()) != int(n):
            raise ValueError(f"Changed reserve {name}")
        for row in map(json.loads, raw.splitlines()):
            key = row["locale"], row["typo"]
            if key in data:
                raise ValueError("Duplicate input")
            data[key] = row
    return data


def prepare(root):
    data = load_cases(root)
    folder = root / "reserve-run"
    inputs = folder / "core/input"
    inputs.mkdir(parents=True)
    for name in ("all35", "bench39", "ud39", "wf39", "hunspell"):
        (folder / name).symlink_to((root / name).resolve(), target_is_directory=True)
    for locale in LANG.values():
        group = [r for (l, x), r in data.items() if l == locale]
        (inputs / f"{locale}.cases").write_text(
            "".join(r["typo"] + "\t" + r["target"] + "\n" for r in group)
        )
        (inputs / f"{locale}.sources").write_text("external\n" * len(group))
        for kind in ("dev", "devtest"):
            (inputs / f"{locale}.{kind}").touch()


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
