"""Make deterministic training and holdout inputs from ferrolex-words."""
from collections import defaultdict
from hashlib import sha256
from pathlib import Path
import sys
import unicodedata


def digest(value):
    return sha256(value.encode()).digest()


def mutate(locale, word):
    seed = digest(locale + word)
    units = []
    for c in word:
        if unicodedata.category(c).startswith("M") and units:
            units[-1] += c
        else:
            units.append(c)
    if len(units) < 3:
        return None
    # Prefer a missing accent where the spelling has a decomposable Latin
    # or Greek letter. Keep Indic marks with their base during other edits.
    if seed[0] % 4 == 0:
        for i, unit in enumerate(units):
            base = unicodedata.normalize("NFD", unit)[0]
            if base != unit and unicodedata.name(base, "").startswith(("LATIN", "GREEK")):
                units[i] = base
                return "".join(units)
    i = seed[1] % len(units)
    if seed[2] % 3 == 0:
        del units[i]
    elif seed[2] % 3 == 1:
        units.insert(i, units[i])
    else:
        i = min(i, len(units) - 2)
        units[i:i+2] = reversed(units[i:i+2])
    return "".join(units)


def prepare(words, output):
    output.mkdir(parents=True, exist_ok=True)
    suites = defaultdict(list)
    excluded = defaultdict(set)
    for path in sorted((words / "languages").glob("*/tests/typos.tsv")):
        locale = path.parents[1].name
        code = locale[:2]
        if code in {"de", "en", "it", "cs"}:
            continue
        for line in path.read_text(encoding="utf-8").splitlines():
            if line and not line.startswith("#"):
                suites[locale].append(f"{locale}\t{line}\n")
                excluded[code].update(w.casefold() for w in line.split("\t"))
    for locale, tests in suites.items():
        code = locale[:2]
        table = words / "frequencies" / f"{code}.freq.tsv"
        tokens = [line.split("\t")[0] for line in table.read_text(encoding="utf-8").splitlines()
                  if not line.startswith("#")]
        samples = []
        seen = set(excluded[code])
        for word in sorted(tokens, key=lambda w: digest(code + w)):
            if not 3 <= len(word) <= 12 or word.casefold() in seen:
                continue
            typo = mutate(locale, word)
            if not typo or typo == word or typo.casefold() in seen:
                continue
            seen.update((word.casefold(), typo.casefold()))
            samples.append(f"{locale}\t{typo}\t{word}\n")
            if len(samples) == 800:
                break
        (output / f"{locale}.train").write_text("".join(samples), encoding="utf-8")
        (output / f"{locale}.test").write_text("".join(tests), encoding="utf-8")


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), Path(sys.argv[2]))
