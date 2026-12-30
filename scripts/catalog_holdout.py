"""Independent, local-only checks on additional AutoCorrect and LanguageTool pairs."""
from collections import defaultdict
from pathlib import Path
import re
import sys
from xml.etree import ElementTree

from catalog_samples import digest
from learn_errors import edits


def language_tool(directory, code):
    # Extract only literal examples, never resolve grammar DTDs or entities.
    grammar = directory / f"{code}.grammar.xml"
    if grammar.exists():
        xml = re.sub(r"<!--.*?-->", "", grammar.read_text(encoding="utf-8"), flags=re.S)
        for tag, body in re.findall(r"<example\b([^>]*)>(.*?)</example>", xml, re.S):
            correction = re.search(r"""\bcorrection=(["'])(.*?)\1""", tag)
            markers = re.findall(r"<marker>([^<]+)</marker>", body)
            if correction and len(markers) == 1:
                yield markers[0], correction[2]
    for path in sorted(directory.glob(f"{code}.replace*.txt")):
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.startswith("#") or "=" not in line:
                continue
            left, _, right = line.split("\t")[0].partition("=")
            for word in left.split("|"):
                yield word, right


def office(path):
    ns = "{http://openoffice.org/2001/block-list}"
    if path.exists():
        for row in ElementTree.parse(path).getroot():
            yield row.get(ns + "abbreviated-name", ""), row.get(ns + "name", "")


def fresh(pairs, seen, short_edits):
    targets = defaultdict(set)
    for a, b in pairs:
        if not (a.isalpha() and b.isalpha() and 3 <= min(len(a), len(b))
                and max(len(a), len(b)) <= 20 and a.casefold() != b.casefold()):
            continue
        if a.casefold() in seen or b.casefold() in seen:
            continue
        if short_edits and (abs(len(a) - len(b)) > 2 or len(list(edits(b, a))) > 2):
            continue
        targets[a].add(b)
    return [(a, next(iter(bs))) for a, bs in targets.items() if len(bs) == 1]


def prepare(directory, lo, lt):
    for path in sorted(directory.glob("*.train")):
        locale = path.stem
        code = locale[:2]
        seen = {word.casefold() for ext in ("train", "office", "test")
                for file in directory.glob(f"{code}*.{ext}")
                for line in file.read_text(encoding="utf-8").splitlines()
                for word in line.split("\t")[1:]}
        name = locale.replace("_", "-") if code in ("pt", "lb") else code
        for suite, pairs in (("reserve", office(lo / f"{name}.xml")),
                             ("rules", language_tool(lt, code))):
            selected = fresh(pairs, seen, suite == "rules")
            rows = sorted((f"{locale}\t{a}\t{b}\n" for a, b in selected), key=digest)[:1200]
            if rows:
                path.with_suffix("." + suite).write_text("".join(rows), encoding="utf-8")
                seen.update(w.casefold() for line in rows for w in line.rstrip().split("\t")[1:])


if __name__ == "__main__":
    prepare(*(Path(arg) for arg in sys.argv[1:]))
