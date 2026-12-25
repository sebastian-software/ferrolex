#!/usr/bin/env python3
"""Writes small dictionaries with random directives for the comparison with Lucene.

Real dictionaries use only a few combinations of directives. These use many more, with
few letters, so that affixes, compounds, and suggestions often apply. The same seed gives
the same files.
"""

import argparse
import random
from pathlib import Path

ALPHABETS = ["ab", "abc", "abs", "aeis", "absß", "abcdefg", "aöü", "iıab", "ab'", "ab-"]
AFFIX_FLAGS = range(6)
DIRECTIVES_WITH_FLAG = [
    "NEEDAFFIX",
    "ONLYINCOMPOUND",
    "CIRCUMFIX",
    "KEEPCASE",
    "FORBIDDENWORD",
    "NOSUGGEST",
    "SUBSTANDARD",
    "FORCEUCASE",
    "COMPOUNDFLAG",
    "COMPOUNDBEGIN",
    "COMPOUNDMIDDLE",
    "COMPOUNDEND",
    "COMPOUNDPERMITFLAG",
    "COMPOUNDFORBIDFLAG",
]


class Generator:
    """Generates one dictionary."""

    def __init__(self, seed: str) -> None:
        self.random = random.Random(seed)
        self.letters = self.random.choice(ALPHABETS)
        self.flag_type = self.random.choice([None, None, "long", "num", "UTF-8"])
        self.has_compounds = self.chance(0.45)
        self.flags = [self.flag(number) for number in AFFIX_FLAGS]

    def chance(self, probability: float) -> bool:
        return self.random.random() < probability

    def word(self, shortest: int, longest: int) -> str:
        length = self.random.randint(shortest, longest)
        return "".join(self.random.choice(self.letters) for _ in range(length))

    def flag(self, number: int) -> str:
        if self.flag_type == "num":
            return str(number + 1)
        letter = chr(ord("A") + number)
        return letter + "x" if self.flag_type == "long" else letter

    def some_flags(self, most: int) -> str:
        separator = "," if self.flag_type == "num" else ""
        count = self.random.randint(1, most)
        return separator.join(self.random.choice(self.flags) for _ in range(count))

    def table(self, name: str, rows: list[str]) -> list[str]:
        return [f"{name} {len(rows)}", *(f"{name} {row}" for row in rows)]

    def rows(self, most: int, row) -> list[str]:
        return [row() for _ in range(self.random.randint(1, most))]

    def affix_file(self) -> str:
        lines = ["SET UTF-8"]
        if self.flag_type:
            lines.append(f"FLAG {self.flag_type}")
        if self.chance(0.15):
            lines.append("LANG " + self.random.choice(["de_DE", "tr_TR", "hu_HU", "en_US"]))
        lines += self.special_flags()
        for name, probability in [
            ("COMPLEXPREFIXES", 0.1),
            ("FULLSTRIP", 0.3),
            ("CHECKSHARPS", 0.2 if "ß" in self.letters else 0),
        ]:
            if self.chance(probability):
                lines.append(name)
        if self.has_compounds:
            lines += self.compound_directives()
        lines += self.suggestion_directives()
        lines += self.conversions()
        for number in AFFIX_FLAGS:
            lines += self.affix(self.flag(number))
        return "\n".join(lines) + "\n"

    def special_flags(self) -> list[str]:
        lines = []
        for number, name in enumerate(DIRECTIVES_WITH_FLAG, start=10):
            is_possible = self.has_compounds or "COMPOUND" not in name
            if is_possible and self.chance(0.7 if name == "COMPOUNDFLAG" else 0.4):
                lines.append(f"{name} {self.flag(number)}")
                self.flags.append(self.flag(number))
        return lines

    def compound_directives(self) -> list[str]:
        lines = [
            name
            for name in [
                "CHECKCOMPOUNDDUP",
                "CHECKCOMPOUNDCASE",
                "CHECKCOMPOUNDTRIPLE",
                "SIMPLIFIEDTRIPLE",
                "CHECKCOMPOUNDREP",
            ]
            if self.chance(0.2)
        ]
        if self.chance(0.7):
            lines.append(f"COMPOUNDMIN {self.random.randint(1, 3)}")
        if self.chance(0.2):
            lines.append(f"COMPOUNDWORDMAX {self.random.randint(1, 4)}")
        if self.chance(0.3):
            lines += self.table("COMPOUNDRULE", self.rows(3, self.compound_rule))
        if self.chance(0.3):
            lines += self.table("CHECKCOMPOUNDPATTERN", self.rows(3, self.compound_pattern))
        return lines

    def compound_rule(self) -> str:
        return "".join(
            f"({self.flag(self.random.choice(AFFIX_FLAGS))}){self.random.choice(['', '*', '?'])}"
            for _ in range(self.random.randint(1, 4))
        )

    def compound_pattern(self) -> str:
        end = self.word(1, 2) + self.random.choice(["", "/" + self.flags[0]])
        begin = self.random.choice([self.word(1, 2), f"{self.word(0, 1)}/{self.flags[1]}"])
        return end + " " + begin + self.random.choice(["", " " + self.word(1, 2)])

    def suggestion_directives(self) -> list[str]:
        pick = self.random.choice
        letters = self.letters.strip("'-")
        lines = []
        if self.chance(0.7):
            lines.append("TRY " + letters + pick(["", "xy", "A"]))
        if self.chance(0.2):
            lines.append(f"KEY {pick(letters)}{pick(letters)}|{letters}")
        if self.chance(0.4):
            lines += self.table("REP", self.rows(4, self.replacement))
        if self.chance(0.4):
            lines += self.table("MAP", self.rows(2, self.related_characters))
        if self.chance(0.2):
            first, last = letters[0], letters[-1]
            breaks = ["-", "'", first, "^" + first, last + "$", letters]
            lines += self.table("BREAK", self.random.sample(breaks, self.random.randint(1, 3)))
        if self.chance(0.2):
            lines.append(f"MAXNGRAMSUGS {self.random.randint(0, 6)}")
        if self.chance(0.1):
            lines.append(f"MAXDIFF {self.random.randint(0, 10)}")
        lines += [name for name in ["ONLYMAXDIFF", "NOSPLITSUGS"] if self.chance(0.1)]
        return lines

    def replacement(self) -> str:
        pick = self.random.choice
        pattern = pick(["", "^"]) + self.word(1, 3) + pick(["", "$"])
        return f"{pattern} {self.word(1, 3)}{pick(['', '_' + self.word(1, 2)])}"

    def related_characters(self) -> str:
        first, last = self.letters[0], self.letters[-1]
        return self.random.choice(
            [
                self.letters,
                f"{first}({self.word(1, 2)})",
                f"({self.word(1, 2)})({self.word(1, 2)}){last}",
            ]
        )

    def conversions(self) -> list[str]:
        lines = []
        if self.chance(0.1):
            lines.append("IGNORE " + self.random.choice(["'", "-", self.letters[-1]]))
        for name in ["ICONV", "OCONV"]:
            if self.chance(0.12):
                sources = sorted(set(self.rows(3, lambda: self.word(1, 2))))
                rows = [f"{source} {self.word(1, 2)}" for source in sources]
                lines += self.table(name, rows)
        return lines

    def affix(self, flag: str) -> list[str]:
        kind = self.random.choice(["PFX", "SFX", "SFX"])
        rules = [f"{kind} {flag} {rule}" for rule in self.rows(4, self.affix_rule)]
        return [f"{kind} {flag} {self.random.choice('YYN')} {len(rules)}", *rules]

    def affix_rule(self) -> str:
        pick = self.random.choice
        first, last = self.letters[0], self.letters[-1]
        strip = pick(["0", "0", self.word(1, 2)])
        text = pick(["0", self.word(1, 3), self.word(1, 2), self.word(1, 1)])
        if self.chance(0.4):
            text += "/" + self.some_flags(3)
        conditions = [".", ".", f"[{first}]", f"[^{first}]", last, f"[{self.letters}]{first}"]
        condition = pick(conditions)
        if strip != "0" and condition != "." and self.chance(0.7):
            condition = strip
        return f"{strip} {text} {condition}"

    def dictionary_file(self) -> str:
        has_morphological_data = self.chance(0.25)
        longest = self.random.choice([3, 5, 9])
        # The search for similar entries keeps the best 100 of them.
        most = self.random.choice([60, 60, 60, 400])
        entries = self.rows(most, lambda: self.entry(longest, has_morphological_data))
        return "\n".join([str(len(entries)), *entries]) + "\n"

    def entry(self, longest: int, has_morphological_data: bool) -> str:
        entry = self.word(1, longest)
        case = self.random.random()
        if case < 0.15:
            entry = entry.capitalize()
        elif case < 0.2:
            entry = entry.upper()
        elif case < 0.24:
            entry = entry[:2] + entry[2:].capitalize()
        elif case < 0.27:
            entry += " " + self.word(1, 3)
        if self.chance(0.7):
            entry += "/" + self.some_flags(4)
        if has_morphological_data and self.chance(0.5):
            fields = ["po:noun", "st:" + self.word(1, 3), "ph:" + self.word(2, 4)]
            entry += " " + self.random.choice(fields)
        return entry


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("count", type=int)
    parser.add_argument("seed", type=int, nargs="?", default=1)
    arguments = parser.parse_args()
    arguments.directory.mkdir(parents=True, exist_ok=True)
    for number in range(arguments.count):
        name = f"random_{arguments.seed}_{number:04}"
        generator = Generator(name)
        path = arguments.directory / name
        path.with_suffix(".aff").write_text(generator.affix_file(), encoding="utf-8")
        path.with_suffix(".dic").write_text(generator.dictionary_file(), encoding="utf-8")


if __name__ == "__main__":
    main()
