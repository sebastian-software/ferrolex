"""Prepare independent single-word AutoCorrect probes. Never use these for training."""
from pathlib import Path
import sys
from xml.etree import ElementTree

from catalog_samples import digest


def probes(directory, sources):
    ns = "{http://openoffice.org/2001/block-list}"
    for path in sorted(directory.glob("*.train")):
        locale = path.stem
        code = locale[:2]
        name = locale.replace("_", "-") if code in ("pt", "lb") else code
        xml = sources / f"{name}.xml"
        if not xml.exists():
            continue
        seen = {word.casefold() for file in directory.glob(code + "*.train")
                for line in file.read_text(encoding="utf-8").splitlines()
                for word in line.split("\t")[1:]}
        pairs = set()
        for row in ElementTree.parse(xml).getroot():
            a = row.get(ns + "abbreviated-name", "")
            b = row.get(ns + "name", "")
            if (a.isalpha() and b.isalpha() and a.casefold() != b.casefold()
                    and max(len(a), len(b)) <= 20 and min(len(a), len(b)) >= 3
                    and a.casefold() not in seen and b.casefold() not in seen):
                pairs.add(f"{locale}\t{a}\t{b}\n")
        if pairs:
            path.with_suffix(".office").write_text(
                "".join(sorted(pairs, key=digest)[:400]), encoding="utf-8")


if __name__ == "__main__":
    probes(Path(sys.argv[1]), Path(sys.argv[2]))
