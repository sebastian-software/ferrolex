"""Summarize paired results without mixing external and synthetic errors."""

import sys
from collections import defaultdict

from catalog_report import table


def report(lines):
    groups = defaultdict(list)
    for line in lines:
        locale, kind, *values = line.split()
        groups[kind].append((locale, list(map(int, values))))
    print("# Cross-language ranking results\n")
    print(
        "See [methods and limitations](catalog-transfer.md). Triples count exact hits at ranks 1, 3 and 10. Available counts targets in the expanded pool."
    )
    for kind in ("devtest", "cases", "office", "reserve", "rules", "merlin"):
        rows = groups[kind]
        if not rows:
            raise ValueError(f"Missing {kind}")
        total = list(map(sum, zip(*(r for _, r in rows))))
        print(f"\n## {kind}\n")
        table(
            [
                "Locale",
                "Cases",
                "Plain",
                "Reordered",
                "Expanded",
                "Without context",
                "Available",
            ],
            (
                [
                    name,
                    str(r[0]),
                    *[" / ".join(map(str, r[i : i + 3])) for i in (1, 5, 9, 13)],
                    str(r[12]),
                ]
                for name, r in [("Total", total), *rows]
            ),
        )


if __name__ == "__main__":
    report(sys.stdin)
