"""Measure observed single-word spelling errors without copying them into tests."""
import argparse
from collections import defaultdict
import csv
from hashlib import sha256
from pathlib import Path
import subprocess
from xml.etree import ElementTree
from zipfile import ZipFile


def verify(path, digest):
    if sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(f"unexpected corpus snapshot: {path}")


def english(path):
    verify(path, "5c10e36886fdba25e4c78ace49c0ade6a97fe87ac1f1d9f7d50efac784eccb05")
    with path.open(encoding="utf-8", newline="") as stream:
        for row in csv.DictReader(stream, delimiter="\t"):
            if row["Type"] == "M":
                yield row["Misspelling"], row["Correction"]


def merlin(path, language, category_filter="O_Graph"):
    verify(path, "9113f045f28c07420c09e39ae8e3f4cf02ad27f22c57640e7a421cefb4476b8b")
    with ZipFile(path) as archive:
        for name in archive.namelist():
            if f"/{language}/" not in name or not name.endswith(".exb"):
                continue
            # Some v1.2 files contain a literal ampersand in an event.
            xml = archive.read(name).replace(b">&</event>", b">&amp;</event>")
            root = ElementTree.fromstring(xml)
            # Join only exact time spans. Do not align whole sentences by guesswork.
            tiers = {key: defaultdict(set) for key in ("tok", "TH1", "markable_scheme")}
            for tier in root.iter("tier"):
                category = tier.get("category")
                if category in tiers:
                    for event in tier.findall("event"):
                        span = event.get("start"), event.get("end")
                        tiers[category][span].add(event.text or "")
            for span, labels in tiers["markable_scheme"].items():
                if category_filter in labels:
                    original, target = tiers["tok"][span], tiers["TH1"][span]
                    if len(original) == len(target) == 1:
                        yield next(iter(original)), next(iter(target))


def native(directory, locale, mode, words):
    command = ["target/hunspell/check", mode, directory / f"{locale}.aff", directory / f"{locale}.dic"]
    data = "".join(word + "\n" for word in words)
    rows = subprocess.check_output(command, input=data, encoding="utf-8").splitlines()
    if len(rows) != len(words):
        raise ValueError(f"{locale}: unexpected number of native results")
    return rows


def extract(rows, excluded, directory, locale):
    changes = defaultdict(set)
    for a, b in rows:
        if a.isalpha() and b.isalpha() and a.casefold() != b.casefold():
            changes[a].add(b)
    pairs = sorted((a, next(iter(targets))) for a, targets in changes.items() if len(targets) == 1)
    fresh = [(a, b) for a, b in pairs if a.casefold() not in excluded and b.casefold() not in excluded]
    words = sorted({word for pair in fresh for word in pair})
    accepted = dict(zip(words, native(directory, locale, "spell", words)))
    eligible = [(a, b) for a, b in fresh if accepted[a] == "0" and accepted[b] == "1"]
    print(locale, "unambiguous", len(pairs), "fresh", len(fresh), "eligible", len(eligible), flush=True)
    if not eligible:
        raise ValueError(f"{locale}: empty sample")
    return eligible


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("toefl", type=Path)
    parser.add_argument("merlin", type=Path)
    parser.add_argument("dictionaries", type=Path)
    parser.add_argument("--score", action="store_true", help="also measure native Hunspell")
    args = parser.parse_args()
    excluded = {
        word.casefold()
        for path in Path("tests/data").glob("misspellings*.tsv")
        for line in path.read_text(encoding="utf-8").splitlines()
        if not line.startswith("#")
        for word in line.split("\t")[1:]
    }
    output = Path("target/observed.tsv")
    samples = {}
    for locale, rows in [("en_US", english(args.toefl)), ("de_DE", merlin(args.merlin, "german"))]:
        samples[locale] = extract(rows, excluded, args.dictionaries, locale)
    credits = (
        "# Adapted error pairs, CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/\n"
        "# Flor, Fried and Rozovskaya, TOEFL-Spell https://github.com/EducationalTestingService/TOEFL-Spell\n"
        "# Wisniewski et al., MERLIN v1.2 https://hdl.handle.net/20.500.12124/59\n"
    )
    output.write_text(credits + "".join(
        f"{loc}\t{a}\t{b}\n" for loc, pairs in samples.items() for a, b in pairs
    ), encoding="utf-8")
    print(output, sha256(output.read_bytes()).hexdigest(), flush=True)
    if args.score:
        for locale, pairs in samples.items():
            results = native(args.dictionaries, locale, "all", [a for a, _ in pairs])
            suggestions = [row.split("\t") for row in results]
            hits = [sum(b in words[:k] for (_, b), words in zip(pairs, suggestions))
                    for k in (1, 3, None)]
            print(locale, "Hunspell", len(pairs), *hits, flush=True)


if __name__ == "__main__":
    main()
