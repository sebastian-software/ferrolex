"""Build local spelling probes from FLORES-200. Do not redistribute sentences."""

import sys
import tarfile
import unicodedata
from hashlib import sha256
from pathlib import Path

from catalog_samples import digest, mutate

CODES = dict(
    item.split(":")
    for item in [
        "ar:arb_Arab",
        "bg:bul_Cyrl",
        "bn:ben_Beng",
        "cs:ces_Latn",
        "da:dan_Latn",
        "de:deu_Latn",
        "el:ell_Grek",
        "en:eng_Latn",
        "es:spa_Latn",
        "et:est_Latn",
        "fa:pes_Arab",
        "fi:fin_Latn",
        "fr:fra_Latn",
        "hi:hin_Deva",
        "hr:hrv_Latn",
        "hu:hun_Latn",
        "id:ind_Latn",
        "it:ita_Latn",
        "ko:kor_Hang",
        "lb:ltz_Latn",
        "lt:lit_Latn",
        "lv:lvs_Latn",
        "nb:nob_Latn",
        "nl:nld_Latn",
        "nn:nno_Latn",
        "pl:pol_Latn",
        "pt:por_Latn",
        "ro:ron_Latn",
        "ru:rus_Cyrl",
        "sk:slk_Latn",
        "sl:slv_Latn",
        "sv:swe_Latn",
        "tr:tur_Latn",
        "uk:ukr_Cyrl",
        "vi:vie_Latn",
    ]
)


def token(text):
    return (
        text
        if text
        and text[0].isalpha()
        and all(c.isalpha() or unicodedata.category(c).startswith("M") for c in text)
        else ""
    )


def samples(locale, lines, excluded, split):
    examples = {}
    for sentence in lines:
        words = [""] + unicodedata.normalize("NFC", sentence).split() + [""]
        # Short Vietnamese syllables are often the only token before punctuation.
        if locale == "vi_VN":
            words = [w.strip('.,;:!?“”()[]"') for w in words]
        for left, word, right in zip(words, words[1:], words[2:]):
            if (2 if locale == "vi_VN" else 3) <= len(word) <= 11 and token(word):
                examples.setdefault(word, (token(left), token(right)))
    for word in sorted(examples, key=lambda w: digest(split + w)):
        typo = mutate("flores" + locale[:2], word)
        if locale == "vi_VN" and (not typo or typo == word or len(typo) < len(word)):
            typo = word + word[-1]
        if not typo or typo.casefold() == word.casefold():
            continue
        if word.casefold() in excluded or typo.casefold() in excluded:
            continue
        excluded.update((word.casefold(), typo.casefold()))
        yield (typo, word, *examples[word])


def prepare(archive, directory, prior):
    if (
        sha256(archive.read_bytes()).hexdigest()
        != "b8b0b76783024b85797e5cc75064eb83fc5288b41e9654dabc7be6ae944011f6"
    ):
        raise ValueError("unexpected FLORES snapshot")
    with tarfile.open(archive) as source:
        for path in sorted(directory.glob("*.cases")):
            locale = path.stem
            code = locale[:2]
            excluded = set()
            for ext in ("cases", "train", "office", "reserve", "rules"):
                for file in (directory if ext == "cases" else prior).glob(
                    f"{code}*.{ext}"
                ):
                    for row in file.read_text(encoding="utf-8").splitlines():
                        excluded.update(w.casefold() for w in row.split("\t")[-2:])
            for split in ("devtest", "dev"):
                key = f"./flores200_dataset/{split}/{CODES[code]}.{split}"
                lines = source.extractfile(key).read().decode().splitlines()
                with path.with_suffix("." + split).open("w", encoding="utf-8") as out:
                    for case in samples(locale, lines, excluded, split):
                        print(*case, sep="\t", file=out)


if __name__ == "__main__":
    prepare(*(Path(arg) for arg in sys.argv[1:]))
