# ferrolex

ferrolex recognizes correctly spelled words and proposes corrections for
misspelled ones, using Hunspell-format dictionaries and plain word lists.

## Language

### Words and results

**Recognition**:
The decision whether one word counts as correctly spelled.
_Avoid_: Lookup, validation, matching

**Suggestion**:
A proposed correction for a word that recognition rejected.
_Avoid_: Candidate, replacement, autocorrect

**Stem**:
A spelling that is listed as an entry in a dictionary.
_Avoid_: Root, lexeme, base word

**Affix**:
A prefix or suffix that a dictionary allows on a stem to form another word.
_Avoid_: Ending, inflection

**Compound**:
A word formed by joining several stems under the rules of a dictionary.
_Avoid_: Joined word, composite

### Word sources

**Hunspell dictionary**:
A pair of `.aff` and `.dic` files that together define stems, affixes, and
compound rules for one language.
_Avoid_: Language file, lexicon

**Word list**:
A plain list of accepted spellings without affixes or compound rules.
_Avoid_: Dictionary

**User dictionary**:
The word list a user or project extends at run time.
_Avoid_: Custom dictionary, overlay

### The engine and its references

**Hunspell engine**:
The part of ferrolex that performs recognition and suggestions for Hunspell
dictionaries. It does not serve word lists.
_Avoid_: Importer, language library

**Lucene reference**:
The pinned release of Apache Lucene's `analysis.hunspell` package that the
Hunspell engine is ported from. It is not Lucene's language analysis as a whole.
_Avoid_: Lucene, upstream

**Parity**:
The state in which the Hunspell engine and the Lucene reference give the same
result for the same dictionary and word.
_Avoid_: Compatibility, equivalence

**Deviation**:
A documented, intentional difference between the Hunspell engine and the Lucene
reference, made to match Hunspell itself.
_Avoid_: Bug fix, improvement, patch
