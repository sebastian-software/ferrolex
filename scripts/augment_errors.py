"""Generate two typing errors per observed correction for training only."""
from hashlib import sha256
from pathlib import Path
import sys


def mutate(locale, word, second):
    rows = ("qwertyuiop", "asdfghjkl", "zxcvbnm") if locale == "en_US" else (
        "qwertzuiopü", "asdfghjklöä", "yxcvbnm")
    seed = sha256((locale + word).encode()).digest()
    # Pair a length-changing edit with one that preserves length.
    op = (seed[4] % 4) ^ (2 if second else 0)
    if second:
        seed = seed[6:]
    i = int.from_bytes(seed[:4], "big") % len(word)
    if op == 0:
        return word[:i] + word[i+1:]
    if op == 1:
        i = min(i, len(word) - 2)
        return word[:i] + word[i:i+2][::-1] + word[i+2:]
    key = word[i].lower()
    for row in rows:
        if key in row:
            j = row.index(key)
            other = row[j+1 if j == 0 or (seed[5] % 2 and j+1 < len(row)) else j-1]
            return word[:i] + (other.upper() if word[i].isupper() else other) + word[i+(op == 2):]
    return word


def main():
    lines = Path(sys.argv[1]).read_text(encoding="utf-8").splitlines()
    pairs = [row.split("\t") for row in lines if not row.startswith("#")]
    excluded = {
        word.casefold()
        for path in Path("tests/data").glob("misspellings*.tsv")
        for line in path.read_text(encoding="utf-8").splitlines()
        if not line.startswith("#")
        for word in line.split("\t")[1:]
    }
    for line in lines:
        if line.startswith("#"):
            print(line)
    seen = {(loc, typo.casefold()) for loc, typo, _ in pairs}
    for locale, word in sorted({(loc, target) for loc, _, target in pairs}):
        if len(word) < 4:
            continue
        for second in (False, True):
            typo = mutate(locale, word, second)
            key = locale, typo.casefold()
            if typo != word and key not in seen and typo.casefold() not in excluded:
                print(locale, typo, word, sep="\t")
                seen.add(key)


if __name__ == "__main__":
    main()
