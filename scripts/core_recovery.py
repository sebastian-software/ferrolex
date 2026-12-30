"""Generate a bounded second pass for learner errors across core languages."""

from collections import defaultdict

from catalog_study import accepted_words
from catalog_vectors import fold


def variants(typo, original, index, vocabulary):
    from rapidfuzz import process
    from rapidfuzz.distance import Levenshtein

    choices = set()
    for word in original:
        if word.isalpha():
            choices.update((word.lower(), word.capitalize()))
    key = fold(typo)
    choices.update(index.get(key, ()))
    if len(key) >= 4 and (len(original) <= 5 or typo.isupper()):
        limit = 2 if len(key) < 8 else 3
        for match, _, _ in process.extract(
            key, vocabulary, scorer=Levenshtein.distance, score_cutoff=limit, limit=24
        ):
            choices.update(index[match])
    choices.update(w.capitalize() for w in list(choices))
    return choices.difference(original, {typo})


def recovery(root, locale, groups, freq):
    index = defaultdict(list)
    for word in sorted(freq, key=lambda w: (-freq[w], w)):
        if word.isalpha() and 2 <= len(word) <= 24:
            index[fold(word)].append(word)
    vocabulary = list(index)
    matches = {}
    for rows in groups.values():
        for typo, _, _, _, _, *plain in rows:
            key = typo, tuple(plain)
            if key not in matches:
                matches[key] = variants(typo, plain, index, vocabulary)
    accepted = accepted_words(root, locale, sorted(set().union(*matches.values())))
    return {key: choices & accepted for key, choices in matches.items()}
