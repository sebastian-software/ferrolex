"""Print the checked-in catalog tables from aggregate scores."""

import sys
from pathlib import Path


def hits(row, index):
    return " / ".join(row[index : index + 3])


def totals(rows):
    return ["", ""] + [
        str(sum(int(n) for n in column)) for column in zip(*(row[2:16] for row in rows))
    ]


def table(columns, rows):
    print("| " + " | ".join(columns) + " |")
    print("| --- |" + " ---: |" * (len(columns) - 1))
    for row in rows:
        print("| " + " | ".join(row) + " |")


def report(root):
    groups = {name: [] for name in ("devtest", "cases", "hunspell", "lucene")}
    external = []
    for path in sorted((root / "score").iterdir()):
        rows = [line.split() for line in path.read_text().splitlines()]
        if [r[1] for r in rows] != list(groups) or rows[0][2] != "1000":
            raise ValueError(f"incomplete scores for {path.name}")
        for row in rows:
            groups[row[1]].append(row)
        for line in (root / "external" / path.name).read_text().splitlines():
            external.append(line.split())
    probes = groups["devtest"]
    if len(probes) != 39 or not external:
        raise ValueError("incomplete catalog")
    print("# Catalog ranking results\n")
    print(
        "See [methods and limitations](catalog-study.md). Each triple counts exact hits at ranks 1, 3 and 10.\n"
    )
    print("\n## Synthetic errors\n")
    summary = []
    for name, pos in [
        ("Plain", 4),
        ("Reordered", 8),
        ("Expanded without context", 20),
        ("Expanded", 12),
    ]:
        summary.append(
            [
                name,
                str(sum(int(r[2]) for r in probes)),
                *[str(sum(int(r[i]) for r in probes)) for i in range(pos, pos + 4)],
            ]
        )
    table(["Method", "Cases", "First", "Top 3", "Top 10", "Retrieved"], summary)
    print(
        "Each row has 1,000 cases. Missing counts targets absent after expansion. Weights govern frequency, context, edit history and reversal.\n"
    )
    table(
        ["Locale", "Plain", "Reordered", "Expanded", "Missing", "Timeouts", "Weights"],
        (
            [
                r[0],
                hits(r, 4),
                hits(r, 8),
                hits(r, 12),
                str(1000 - int(r[15])),
                r[3],
                " ".join(r[16:20]),
            ]
            for r in probes
        ),
    )
    print("\n## Regression pairs\n")
    comparisons = [groups[k] for k in ("cases", "hunspell", "lucene")]
    table(
        [
            "Locale",
            "Cases",
            "Plain",
            "Expanded",
            "Hunspell",
            "Lucene",
            "Lucene timeouts",
        ],
        (
            [
                r[0] or "Total",
                r[2],
                hits(r, 4),
                hits(r, 12),
                hits(h, 4),
                hits(l, 4),
                l[3],
            ]
            for r, h, l in [list(map(totals, comparisons)), *zip(*comparisons)]
        ),
    )
    print("\n## Previously collected external lists\n")
    table(
        ["Locale", "Source", "Cases", "Plain", "Expanded"],
        (
            [r[0] or "Total", r[1], r[2], hits(r, 3), hits(r, 7)]
            for r in [totals(external), *external]
        ),
    )


if __name__ == "__main__":
    report(Path(sys.argv[1]))
