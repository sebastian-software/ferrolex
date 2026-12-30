"""Verify frozen holdout bytes before creating any probes."""

import json
from hashlib import sha256
from pathlib import Path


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
