"""Additional ranking evidence for the 14 core dictionaries."""

from collections import Counter
from math import log2

from catalog_vectors import fold
from learn_errors import edits

LAYOUTS = {
    "de": "qwertzuiopü asdfghjklöä yxcvbnm",
    "fr": "azertyuiop qsdfghjklm wxcvbn",
    "ru": "йцукенгшщзхъ фывапролджэ ячсмитьбю",
    "sv": "qwertyuiopå asdfghjklöä zxcvbnm",
    "es": "qwertyuiop asdfghjklñ zxcvbnm",
    "pt": "qwertyuiop asdfghjklç zxcvbnm",
}


def keys(code):
    layout = LAYOUTS.get(code, "qwertyuiop asdfghjkl zxcvbnm")
    return {
        c: (i + j * 0.25, j)
        for j, row in enumerate(layout.split())
        for i, c in enumerate(row)
    }


def close(key, a, b):
    if a not in key or b not in key:
        return False
    x, y = key[a]
    i, j = key[b]
    return a != b and abs(i - x) <= 1.25 and abs(j - y) <= 1


def grams(word):
    value = "^^" + word + "$$"
    return [value[i : i + 3] for i in range(len(value) - 2)]


class Evidence:
    def __init__(self, code, freq):
        self.key = keys(code)
        self.freq = freq
        self.triples = Counter()
        self.stems = Counter()
        for word, n in freq.items():
            if word.isalpha():
                for gram in grams(word):
                    self.triples[gram] += min(n, 100)
                for k in range(1, min(5, len(word) - 2)):
                    self.stems[word[:-k]] += 1

    def __call__(self, typo, word):
        a, b = typo.lower(), word.lower()
        changes = list(edits(b, a))
        values = [log2(1 + self.triples[g]) for g in grams(b)]
        suffix = max(
            [self.stems[b[:-k]] for k in range(1, min(5, len(b) - 2))], default=0
        )
        compound = max(
            [min(self.freq[b[:i]], self.freq[b[i:]]) for i in range(3, len(b) - 2)],
            default=0,
        )
        return [
            min(values),
            sum(values) / len(values),
            log2(1 + suffix),
            log2(1 + compound),
            any(close(self.key, x, y) for _, x, y in changes),
            any(kind == "swap" for kind, _, _ in changes),
            a[:3] == b[:3],
            a[-3:] == b[-3:],
            a[:2] == b[:2],
            a[-2:] == b[-2:],
            any(b[i - 1] == b[i] for i in range(1, len(b))),
            a == fold(b),
            len(fold(a)) - len(fold(b)),
        ]


def initials(typo, choices, alphabet, freq):
    """Recover a missing uppercase initial without changing the rest of the token."""
    if typo.islower() or typo.isupper():
        for letter in alphabet:
            form = letter.upper() + typo
            if len(letter.upper()) == 1 and (freq[form.lower()] or len(typo) >= 4):
                yield form
    if len(typo) <= 3 and typo[:1].isupper():
        for i in range(1, len(typo) + 1):
            for letter in alphabet:
                form = (
                    typo[:i] + (letter.upper() if typo.isupper() else letter) + typo[i:]
                )
                if freq[form.lower()]:
                    yield form
    for word in choices:
        if len(word) == len(typo) + 1 and word[1:] == typo:
            yield word.capitalize()
