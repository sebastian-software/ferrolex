"""Evaluate neighboring words on MERLIN, excluding each query document from counts."""
import argparse
from collections import Counter, defaultdict
from math import log2
from pathlib import Path
from xml.etree import ElementTree
from zipfile import ZipFile

from learn_errors import fit, fold, read, scores


def span(event):
    return event.get("start"), event.get("end")


def contexts(archive, wanted, language="german"):
    total = Counter()
    examples = {}
    for name in sorted(archive.namelist()):
        if f"/{language}/" not in name or not name.endswith(".exb"):
            continue
        xml = archive.read(name).replace(b">&</event>", b">&amp;</event>")
        tiers = defaultdict(list)
        for tier in ElementTree.fromstring(xml).iter("tier"):
            tiers[tier.get("category")].extend(tier.findall("event"))
        marked = {span(e) for e in tiers["markable_scheme"] if e.text == "O_Graph"}
        targets = {span(e): e.text for e in tiers["TH1"]}
        words = [e.text or "" for e in tiers["tok"]]
        # Count original text only. Punctuation breaks adjacency.
        counts = Counter((a.lower(), b.lower()) for a, b in zip(words, words[1:])
                         if a.isalpha() and b.isalpha())
        total.update(counts)
        for i, event in enumerate(tiers["tok"]):
            key = words[i], targets.get(span(event))
            if key in wanted and span(event) in marked:
                left = words[i - 1].lower() if i else ""
                right = words[i + 1].lower() if i + 1 < len(words) else ""
                examples.setdefault(key, (counts, left, right))
    if wanted - examples.keys():
        raise ValueError("missing annotated context, check the MERLIN snapshot")
    return total, examples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("merlin", type=Path)
    parser.add_argument("observed", type=Path)
    parser.add_argument("augmented", type=Path, nargs="?")
    languages = {"de_DE": "german", "it_IT": "italian", "cs_CZ": "czech"}
    parser.add_argument("--locale", choices=languages, default="de_DE")
    parser.add_argument("--pairs", type=Path, help="Tatoeba pairs matching the candidate frequencies")
    args = parser.parse_args()
    cases = read(args.observed)[args.locale]
    if not cases:
        parser.error("no candidate lists for this locale")
    extra = read(args.augmented)[args.locale] if args.augmented else []
    with args.observed.open(encoding="utf-8") as rows:
        lists = [line.rstrip("\n").split("\t")[3:] for line in rows
                 if line.startswith(args.locale + "\t")]
    with ZipFile(args.merlin) as archive:
        total, examples = contexts(archive, {(c.typo, c.target) for c in cases}, languages[args.locale])
    modes = ["baseline", "context"]
    if args.pairs:
        modes.append("calibrated")
        total = Counter()
        with args.pairs.open(encoding="utf-8") as rows:
            if next(rows).strip() != f"# ferrolex-pairs-v1 {args.locale[:2]}":
                parser.error("wrong language or pair table version")
            for row in rows:
                if not row.startswith("#"):
                    left, right, count = row.split("\t")
                    total[left, right] = int(count)
    hits = Counter()
    for group in range(5):
        model = fit([c for c in cases if fold(c.target) != group], 2, extra)
        for case, words in zip(cases, lists):
            if fold(case.target) != group:
                continue
            document, left, right = examples[case.typo, case.target]
            base = scores(case, model, 2)
            for mode in modes:
                values = base.copy()
                if mode != "baseline":
                    for i, word in enumerate(words[:3*len(values):3]):
                        for pair in ((left, word.lower()), (word.lower(), right)):
                            count = total[pair] if args.pairs else total[pair] - document[pair]
                            if mode == "calibrated":
                                count *= 10 / (10 + max(1, int(words[i*3+1])))
                            values[i] += 0.75 * log2(1 + count)
                order = sorted(range(len(values)), key=values.__getitem__, reverse=True)
                for k in (1, 3, 10):
                    hits[mode, k] += case.correct in order[:k]
    print("mode cases top1 top3 top10")
    for mode in modes:
        print(mode, len(cases), hits[mode, 1], hits[mode, 3], hits[mode, 10])


if __name__ == "__main__":
    main()
