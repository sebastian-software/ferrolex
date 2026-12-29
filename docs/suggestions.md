# Suggestions

ferrolex suggests corrections for misspelled words from two kinds of sources:

- **Hunspell dictionaries** use the suggestion engine of Apache Lucene, which follows
  that of Hunspell. It knows the rules of the dictionary and can suggest inflected
  words and compounds.
- **Word lists**, compiled word lists, and user dictionaries are searched for similar
  words.

```rust
use ferrolex::{SuggestOptions, Suggester, WordList};

let words = WordList::new(["ferrolex", "dictionary"])?;
let suggestions = Suggester::new(&words, SuggestOptions::default()).suggest("ferolex");
assert_eq!(suggestions.words, ["ferrolex"]);
# Ok::<(), ferrolex::WordListError>(())
```

`suggest` does not check whether the word is already correct.

## Hunspell dictionaries

The search tries these in order:

1. changes to the misspelled word: other capitalization, `REP` and `MAP`
   replacements, swapped, missing, additional, and neighboring characters, and words
   that were written as one;
2. if that did not find a good suggestion, the entries of the whole dictionary that
   are most similar to the word, with their inflected forms;
3. for words with hyphens, corrections of the individual parts.

The order of the result is meaningful: the best suggestion comes first. The number of
suggestions depends on the dictionary.

Use `dictionary.with_extended_suggestions(true)` on a loaded `HunspellDictionary`
to keep trying edits after a successful `REP` replacement. For example, swapping
two letters in `Paradesier` finds `Paradeiser` even after a rule found `Paradesir`.
The extended search puts compound-only candidates in a second group. For
title-case input, that group also includes lowercase candidates, so a change
of case alone cannot promote a verb over a capitalized compound.
Within each group it favors a single adjacent swap, a missing or extra doubled
letter, and dictionary replacements (`REP` or `MAP`) in the input's original case.
Ties keep discovery order. The default follows Lucene. Both modes share the same
time limit.

### Time limit

Most searches take a few milliseconds. Some words in some languages take much longer,
because many combinations have to be tried. The search therefore stops after 250 ms and
returns what it has found so far. `completeness` then is `TimeLimitReached` instead of
`Complete`.

`SuggestOptions::with_time_limit` sets another limit, and `None` turns it off. Without a limit,
single words can take minutes with the French or Portuguese dictionary.

The first suggestion for a dictionary builds an index. This takes up to 0.2 seconds for the
dictionaries of the catalog. The limit does not interrupt it, but the time counts, so less
is left for the first search.

The limit also depends on the speed of the machine. Turn it off if results must be the
same everywhere, for example in tests.

## Word lists

Suggestions have at most two edits: missing, additional, wrong, or swapped characters.
They are ordered by the number of edits, then by frequency if the
[compiled word list](binary-format.md#frequency-word-lists) has frequencies, and then
alphabetically. The comparison ignores case. A suggestion follows the capitalization of
the misspelled word if a dictionary accepts it in that form: `Wrod` gives `Word` only if
`Word` is correct, and otherwise `word`.

Up to eight words are returned unless `with_max_results` sets another number. The time limit does not
apply, because the search takes a predictable time.

## Several sources

A `Checker` combines dictionaries. Its suggestions have this order:

1. words from word lists with a single edit;
2. suggestions from Hunspell dictionaries, alternating between them if there are
   several;
3. the remaining words from word lists.

Every word occurs once. `with_max_results` limits the combined list. Several Hunspell
dictionaries share the time limit.

A custom `Dictionary` takes part if it returns itself from `as_candidate_source`, for a
plain set of words, or from `as_suggestion_source`, if it has its own suggestions.

## Quality

The test checks 65 US English and 65 German misspellings, including missing
apostrophes, missing umlauts, and typing errors on neighboring keys. It also tracks
six Austrian German examples from [issue #359](https://github.com/sebastian-software/ferrolex/issues/359)
separately. We chose those six because the engine missed the intended words, so
their scores do not estimate overall accuracy for Austrian German.

| Source | Misspellings | First | Among the first three | Anywhere |
| --- | ---: | ---: | ---: | ---: |
| English dictionary | 65 | 54 | 62 | 64 |
| German dictionary | 65 | 49 | 56 | 60 |
| Austrian German dictionary | 6 | 0 | 0 | 0 |
| English word list | 65 | 52 | 62 | 64 |
| Extended English | 65 | 59 | 63 | 64 |
| Extended German | 65 | 56 | 62 | 63 |
| Extended Austrian German | 6 | 6 | 6 | 6 |

The dictionaries are `en_US`, `de_DE`, and `de_AT` from the [catalog](dictionary-fetching.md).
The English word list contains the dictionary entries without their flags and all
intended corrections, including `a lot` as a single entry. Each typo counts once,
even when two different mistakes have the same correction. The test checks that
the dictionary rejects each typo and accepts each word in the intended correction.

The misspellings are in `tests/data/misspellings.tsv`. New ones have to be your own; do not
copy them from other collections. The test fails if the table above is wrong, and prints
the correct rows and every misspelling whose intended word is not first:

```sh
scripts/fetch-dictionaries.sh target/dictionaries en_US de_DE de_AT
FERROLEX_DICTIONARIES="$PWD/target/dictionaries" \
  cargo test --release --test suggestion_quality -- --ignored --nocapture
```

CI runs it together with the [comparison with Lucene](compatibility-testing.md), which
checks that Hunspell dictionaries give the same suggestions as in Lucene.
