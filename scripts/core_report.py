"""Generate counts for the frozen core comparison."""

import sys
from collections import defaultdict

from catalog_report import table
from core_inputs import LOCALES


def report(lines, recovery=False):
    groups = defaultdict(list)
    for line in lines:
        locale, kind, *fields = line.split()
        if len(fields) != (23 if kind == "reference" else 13):
            raise ValueError(f"{locale}: bad scores")
        groups[kind].append((locale, list(map(int, fields))))
    expected = {
        "devtest": 14000,
        "cases": 1533,
        "github": 1541,
        "learner": 1000,
        "merlin": 979,
        "office": 1908,
        "reserve": 1381,
        "rules": 671,
        "reference": 1251,
    }
    if recovery:
        del expected["reference"]
    for kind, size in expected.items():
        if sum(r[0] for _, r in groups[kind]) != size:
            raise ValueError(f"Unexpected {kind} sample size")
    title, method = (
        ("Core recovery results", "core-recovery.md")
        if recovery
        else ("Core ranking results", "core-ranking.md")
    )
    print(f"# {title}\n")
    print(
        f"See [methods and limitations]({method}). Triples count exact matches at ranks 1, 3 and 10. Pool counts reachable targets."
    )
    for kind in expected:
        rows = groups[kind]
        if not rows or (
            kind in ("devtest", "cases", "github", "reference")
            and sorted(name for name, _ in rows) != sorted(LOCALES)
        ):
            raise ValueError(f"Incomplete {kind} sample")
        total = list(map(sum, zip(*(r for _, r in rows))))
        print(f"\n## {kind}\n")
        header = ["Locale", "N", "Plain", "Control", "Core", "Pool"]
        if recovery:
            header[3:5] = ["Core", "Recovery"]
        if kind == "reference":
            header += ["Hunspell", "Lucene", "Lucene deadlines"]
        body = []
        for name, r in [("Total", total), *rows]:

            def triple(i, row=r):
                return " / ".join(map(str, row[i : i + 3]))

            line = [name, str(r[0]), triple(1), triple(5), triple(9), str(r[12])]
            if kind == "reference":
                line.extend([triple(13), triple(18), str(r[22])])
            body.append(line)
        table(header, body)


if __name__ == "__main__":
    report(sys.stdin, recovery=sys.argv[1:] == ["--recovery"])
