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

## Dictionary bundles with learned ranking

The CLI and Node.js load ranking data automatically when a supported
affix file has both language tables beside it. The CLI loads it only for
`suggest` and `analyze --suggest`, because the other commands do not rank
anything. Keep the credits in `RANKING.md` with these files.

The [v0.6.0 catalog](dictionary-fetching.md#catalog) includes these models.

| Dictionary | Frequencies | Weights |
| --- | --- | --- |
| en_US | en.freq.tsv | en.errors-v2.tsv |
| de_DE, de_AT | de.freq.tsv | de.errors-v2.tsv |
| es_ES | es.freq.tsv | es.errors-v2.tsv |
| fr_FR | fr.freq.tsv | fr.errors-v2.tsv |
| pl_PL | pl.freq.tsv | pl.errors-v2.tsv |
| ru_RU | ru.freq.tsv | ru.errors-v2.tsv |
| tr_TR | tr.freq.tsv | tr.errors-v2.tsv |

Readers prefer v2 weights and fall back to the original `.errors.tsv` file
for older bundles. The other 31 catalog entries use ordinary suggestions.

Newer bundles also support en_GB, pt_PT and pt_BR. The filenames use the
language code inside each locale directory. British English expands candidates
like US English and protects the leading plain suggestion. Spanish and both
Portuguese variants can add checked roots and inflections when a pair table
is supplied. French and Spanish also check a small set of alternative
endings with Hunspell before ranking. Accent and inflection
features use the locale, so keep each set of weights with its dictionary.

### Dictionary rules

Contextual dictionaries can supply a `<language>.rules.tsv` file beside
their v2 weights and pair counts. The CLI installs it with the ranking
tables. A matching locale header allows a new two-letter language and
region to opt in without extending the legacy locale list. Use a clean
directory when changing releases. Without the rules, older packages
still use their basic ranking but may order suggestions differently,
especially for Spanish, French and Portuguese.

Prefer Hunspell REP and MAP for normal replacements. The rule reader
accepts bounded suffix generation and two additive scoring passes.
Hunspell checks all generated forms including NOSUGGEST. Only candidate
lists are cached, so a new neighbor can change the order on a cache hit.
A malformed rule file disables bundle ranking. Rules are limited to
16 KiB, 64 active lines, eight generated endings and eight tests per score.
See the [rule reference](https://github.com/sebastian-software/ferrolex-words/blob/b9fdac5cf01cc35173cef7c09976b21baae7bb82/models/README.md)
for the grammar and data. The older German and English search algorithms
remain available to existing packages. New packages choose search,
word-pair calibration and noun or split handling through their tables.

### Context tables

With matching pair files for en, de, es, fr or pt in these locales, the bundle
uses [calibrated context scores](#calibrating-tatoeba-counts) for queries
with neighboring words. The pair file must be a regular file of at most
8 MiB with sorted, unique pairs. Its language and source SHA-256 header
must match the frequency table. A missing or invalid pair file leaves
single-word ranking available. The loader streams pairs into sorted blocks of
up to eight entries. Each block stores the first word once. A lookup
uses binary search to select a block and scans only that block.

Pair indexing runs alongside dictionary indexing when a worker can start.
Otherwise it runs on the calling thread. Root and inflection searches
use one bit per input prefix to check up to three edits, including adjacent
swaps. The matcher falls back to full alignment for inputs over 31 characters.

`ferrolex analyze --suggest` supplies adjacent words in prose on the same
line, separated by spaces or tabs. It skips context for identifier segments.
In Rust, call `suggester.suggest_with_context("sieze", Some("to"), Some("the"))`
on a `Suggester` using the bundle. Pass `None` at sentence boundaries.
Single-word calls keep their existing order.

An import from bytes has no file location. In Rust, use the same bytes
to attach the bundle, or pass both tables directly to `with_ranking`.

```rust
use ferrolex::import;
use std::{fs, path::Path};

let path = Path::new("de_DE.aff");
let aff = fs::read(path)?;
let dic = fs::read(path.with_extension("dic"))?;
let dictionary = import(&aff, &dic)?.with_bundle(path, &aff, &dic);
if dictionary.has_ranking() {
    println!("{:?}", dictionary.suggest("Vorschalg").words);
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

With a valid bundle, extended suggestions search for roots, inflections,
compounds and multiple edits for misspelled alphabetic inputs of 2–24
characters. After frequency and edit scoring, v2 reranks up to 24 candidates
and v1 reranks up to 10. Search checks its time budget between stages. The
additional indexes take time and memory at import (see the [measurements
below](#wider-search-and-keyboard-distance)). Other inputs, missing tables,
invalid models and unsupported dictionary formats use ordinary suggestions.
`with_extended_suggestions(false)` bypasses both expansion and ranking.

In German and Austrian German v2 bundles, the first dictionary correction
keeps its place going into the model for an adjacent swap. An unlisted
capitalized word can also keep this place for one moved letter or a single
internal gap with a long matching ending. The model still gets the final say.

- A leading swap gets no missing-count penalty in German or US English.
  German also waives it for a leading capitalized form with a single internal
  gap and a long matching ending. The frequency sample drops singletons.
- For a leading German swap supported by a count or an unchanged ending,
  more expensive edits lose up to two doublings of the frequency bonus.
  This keeps the full signal for an unseen final swap such as
  `Kontro` → `Kontor`, where `Konto` is a plausible alternative.
- A rare German first suggestion gains weight if another suggestion adds
  a common inflectional ending. This applies to swaps with an intact ending
  and to capitalized forms that remove an extra internal letter before a
  long matching ending or move a letter across a cluster. For the latter,
  the model discounts one edit and waives the missing-count penalty.
- When a capitalized German input ends in `e`, the model favors a candidate
  that preserves that ending and restores one missing letter inside the
  stem. Both forms must be in the shortlist and absent from the counts.
  This is a spelling heuristic for one plural pattern.
- For a German noun missing one letter, an observed plural in `-s` in the
  shortlist or a matching infinitive in `-en` for a noun in `-er` can support
  an unseen correction. For example, the counts include `schwarzfahren`.
  If the leading suggestion is a singular and the input ends in `s`, an
  observed plural keeps extra weight when its count is at least half the
  singular count. These clues leave the corpus counts unchanged.
- The Austrian dictionary can promote a contracted form such as `Beisl`
  for `Beisel` before scoring. The German model favors this contraction
  only for a leading, capitalized candidate. A frequency entry preserves
  the evidence for contractions and moves across a cluster. Only unseen
  candidates receive a refund for the missing-count penalty.
- German v2 uses neighboring words to distinguish two missing vowels.
  A neuter determiner or an adjective ending in `-es` can favor a diminutive
  in `-erl` (`neues Mistkübrl` → `neues Mistküberl`). Between a determiner
  and a capitalized word, `-ge` can stand for `-ige` (`Die pickge Tischplatte`
  → `Die pickige Tischplatte`). Both rules require another inflection in the
  shortlist. Without context the ranking stays unchanged.
- For lowercase US English, the model discounts an unobserved split such
  as `middle wear` when a single word such as `middleware` shares the first
  component of at least four letters. An observed pair keeps its score.

With the [ferrolex-words v0.6.0 fixtures](https://github.com/sebastian-software/ferrolex-words/tree/v0.6.0/languages)
and bundles, the first-place count rose from 377 to 383 of 387 compared
with `635d3f9`. The Austrian run includes the German cases. Both German
dictionaries gained `Chatbot` and `Podcasts`. Austrian German also gained
`Hendl` and `Schwarzfahrer`. These cases guided development. The separate
regional sample gained `Beisl` and now scores 115 of 120.

The four remaining misses in v0.6.0 involve dictionary flags. With the
[German dictionary changes](https://github.com/sebastian-software/ferrolex-words/pull/45),
both dictionaries also rank `WhatsApp` and `hochsensibel` first.

No model data is included in the Rust or Node packages. The following test downloads the
US English and both German archives and checks how many first suggestions are correct:

```sh
scripts/fetch-dictionaries.sh target/bundles en_US de_DE de_AT
FERROLEX_BUNDLES="$PWD/target/bundles" cargo test --release -p ferrolex-hunspell --test bundles -- --ignored --nocapture
```

On the 1,080 synthetic cases, the v0.6.0 bundles put 336 English, 325 German and
324 Austrian German corrections first. The test uses no timeout. CI runs it with the
[comparison with Lucene](compatibility-testing.md) and fails if one of these numbers, or
one of those for phrases, regional words, and swapped letters, gets smaller.

## Hunspell dictionaries

Use `contains` to check spelling before requesting suggestions.

The search tries these in order:

1. changes to the misspelled word: other capitalization, `REP` and `MAP`
   replacements, swapped, missing, additional, and neighboring characters, and words
   that were written as one;
2. if that did not find a good suggestion, the entries of the whole dictionary that
   are most similar to the word, with their inflected forms;
3. for words with hyphens, corrections of the individual parts.

The order of the result is meaningful: the best suggestion comes first. The number of
suggestions depends on the dictionary.

Rust, the CLI, and Node keep trying edits by default after a successful `REP` replacement. For example, swapping
two letters in `Paradesier` finds `Paradeiser` even after a rule found `Paradesir`.
The extended search puts compound-only candidates in a second group. For
title-case input, that group also includes lowercase candidates, so a change
of case alone cannot promote a verb over a capitalized compound.
Within each group it favors a single adjacent swap, a missing or extra doubled
letter, and dictionary replacements (`REP` or `MAP`) in the input's original case.
If no first-group word is one edit away or a dictionary replacement, a
single nearby compound can move ahead. When several qualify, only dictionary
replacements, adjacent swaps and deletions of a repeated letter move ahead.
Ties keep discovery order. In Rust, call `dictionary.with_extended_suggestions(false)`
for Lucene's original search and order. Both modes share the same time limit.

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

After 32 searches, the next one prepares more data, which [speeds up all later
searches](performance.md#suggestions-without-ranking-data). This takes up to 0.3 seconds,
which do not count towards the limit. Dictionaries with ranking data do it while loading.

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

The [catalog comparison](catalog-quality.md) scores all 39 locales on
ferrolex-words regression cases. The separate evaluation below includes
independent and blind sets for three locales.

The test checks 65 US English and 65 German misspellings, including missing
apostrophes, missing umlauts, and typing errors on neighboring keys. It also tracks
six Austrian German examples from [issue #359](https://github.com/sebastian-software/ferrolex/issues/359)
separately. We chose those six because the engine missed the intended words, so
their scores do not estimate overall accuracy for Austrian German.

| Source | Misspellings | First | Among the first three | Anywhere |
| --- | ---: | ---: | ---: | ---: |
| ferrolex en_US | 65 | 59 | 63 | 64 |
| Hunspell en_US | 65 | 56 | 62 | 64 |
| Lucene mode en_US | 65 | 54 | 62 | 64 |
| ferrolex de_DE | 65 | 56 | 62 | 63 |
| Hunspell de_DE | 65 | 55 | 61 | 62 |
| Lucene mode de_DE | 65 | 49 | 56 | 60 |
| ferrolex de_AT | 6 | 6 | 6 | 6 |
| Hunspell de_AT | 6 | 6 | 6 | 6 |
| Lucene mode de_AT | 6 | 0 | 0 | 0 |
| English word list | 65 | 52 | 62 | 64 |

On these 136 cases, ferrolex put the intended correction first 121 times,
native Hunspell 117 times, and ferrolex in Lucene mode 103 times. We used these
cases to tune the ranking. The scores describe this sample only. Both ferrolex
modes ran without a deadline. Native Hunspell used its own search limits.

Only ferrolex put the intended correction first for `adress`, `aparent`, `finaly`,
`runing`, `Rückrad`, and `Terasse` in the head-to-head comparison with Hunspell.
Hunspell put `cemetery` first for `cemetary` where ferrolex preferred `cometary`.
For `E-Mial`, Hunspell found `E-Mail` first and ferrolex only suggested `Mesial`.

The dictionaries are `en_US`, `de_DE`, and `de_AT` from the [catalog](dictionary-fetching.md).
The English word list contains the dictionary entries without their flags and all
intended corrections, including `a lot` as a single entry. Each typo counts once,
even when two different mistakes have the same correction. The test checks that
the dictionary rejects each typo and accepts each word in the intended correction.

### Follow-up sample

We wrote 100 more cases after the default ranking was merged.
These examples are synthetic, with no typo shared with the original 136 cases.
They include 20 Austrian German words beyond the six known failures.
We used this former holdout to refine compound ranking. It now measures regressions.

| Source | Misspellings | First | Among the first three | Anywhere |
| --- | ---: | ---: | ---: | ---: |
| Holdout ferrolex en_US | 40 | 38 | 39 | 40 |
| Holdout Hunspell en_US | 40 | 37 | 38 | 39 |
| Holdout Lucene mode en_US | 40 | 35 | 38 | 39 |
| Holdout ferrolex de_DE | 40 | 34 | 37 | 38 |
| Holdout Hunspell de_DE | 40 | 35 | 37 | 37 |
| Holdout Lucene mode de_DE | 40 | 31 | 35 | 37 |
| Holdout ferrolex de_AT | 20 | 18 | 19 | 20 |
| Holdout Hunspell de_AT | 20 | 18 | 20 | 20 |
| Holdout Lucene mode de_AT | 20 | 17 | 20 | 20 |

Both ferrolex and Hunspell put the intended correction first in 90 cases
and among the first three in 95. Lucene mode put it first in 83.
The compound rule raised the ferrolex score from 86 to 90 by moving
`Kaffeehaus`, `Maturaprüfung`, `Innenstadt`, and `Kopfhörer` to first place.

### Independent sample

We froze [150 new pairs](../tests/data/misspellings-independent.tsv) in
`dd901bb` before scoring the ranking from `6fadfb6`. Each dictionary gets
50 cases. No typo or target repeats a word from either earlier sample.
We checked spelling eligibility before scoring. Keep these cases out of
ranking development so they remain a separate evaluation.

| Source | Misspellings | First | Among the first three | Anywhere |
| --- | ---: | ---: | ---: | ---: |
| Independent ferrolex en_US | 50 | 45 | 49 | 50 |
| Independent Hunspell en_US | 50 | 44 | 49 | 50 |
| Independent Lucene mode en_US | 50 | 44 | 49 | 50 |
| Independent ferrolex de_DE | 50 | 42 | 47 | 50 |
| Independent Hunspell de_DE | 50 | 41 | 49 | 50 |
| Independent Lucene mode de_DE | 50 | 36 | 46 | 49 |
| Independent ferrolex de_AT | 50 | 44 | 49 | 50 |
| Independent Hunspell de_AT | 50 | 43 | 49 | 49 |
| Independent Lucene mode de_AT | 50 | 39 | 46 | 49 |

Ferrolex ranked 131 targets first, native Hunspell 128 and Lucene mode 119.
Only ferrolex ranked the target first in five cases, including `Schneebal`.
Only Hunspell did so for `desparate` and `Krankenhauß` in this head-to-head
comparison. Hunspell put 147 targets in the first three, ferrolex 145 and
Lucene mode 141. Ferrolex returned all 150 targets somewhere in the list.

These are synthetic errors without sentence context. For example, both
`Erfahrung` and `Erfahrungen` are plausible for `Erfahrungn`, but only the
plural counts here. The small differences do not establish which engine
works best on real text.

### Phrases, regional words and swaps

Three more samples cover errors that totals of mixed samples hide. Each has 40
cases per locale: [phrases](../tests/data/phrases.tsv) that were written as one
word, misspelled [regional words](../tests/data/regional.tsv) with no or a low
frequency, and [swaps](../tests/data/swaps.tsv) of neighboring letters in
everyday and rare words. We wrote and selected them before scoring. They share no
word with the independent and blind samples and may guide development.

| Source | Misspellings | First | Among the first three | Anywhere |
| --- | ---: | ---: | ---: | ---: |
| Phrases ferrolex en_US | 40 | 32 | 37 | 40 |
| Phrases Hunspell en_US | 40 | 32 | 37 | 40 |
| Phrases Lucene mode en_US | 40 | 32 | 37 | 40 |
| Phrases ferrolex de_DE | 40 | 35 | 37 | 37 |
| Phrases Hunspell de_DE | 40 | 35 | 37 | 37 |
| Phrases Lucene mode de_DE | 40 | 32 | 35 | 37 |
| Phrases ferrolex de_AT | 40 | 32 | 35 | 35 |
| Phrases Hunspell de_AT | 40 | 32 | 35 | 35 |
| Phrases Lucene mode de_AT | 40 | 31 | 35 | 35 |
| Regional ferrolex en_US | 40 | 40 | 40 | 40 |
| Regional Hunspell en_US | 40 | 39 | 40 | 40 |
| Regional Lucene mode en_US | 40 | 37 | 40 | 40 |
| Regional ferrolex de_DE | 40 | 37 | 40 | 40 |
| Regional Hunspell de_DE | 40 | 38 | 40 | 40 |
| Regional Lucene mode de_DE | 40 | 37 | 39 | 40 |
| Regional ferrolex de_AT | 40 | 36 | 38 | 38 |
| Regional Hunspell de_AT | 40 | 37 | 38 | 38 |
| Regional Lucene mode de_AT | 40 | 33 | 37 | 37 |
| Swaps ferrolex en_US | 40 | 40 | 40 | 40 |
| Swaps Hunspell en_US | 40 | 40 | 40 | 40 |
| Swaps Lucene mode en_US | 40 | 40 | 40 | 40 |
| Swaps ferrolex de_DE | 40 | 40 | 40 | 40 |
| Swaps Hunspell de_DE | 40 | 40 | 40 | 40 |
| Swaps Lucene mode de_DE | 40 | 40 | 40 | 40 |
| Swaps ferrolex de_AT | 40 | 40 | 40 | 40 |
| Swaps Hunspell de_AT | 40 | 40 | 40 | 40 |
| Swaps Lucene mode de_AT | 40 | 39 | 39 | 39 |

These rows use the dictionaries alone. With [ranking data](#dictionary-bundles-with-learned-ranking),
the English, German and Austrian German first places are 39, 40 and 39 for phrases,
40, 38 and 36 for regional words, and 39, 40 and 40 for swaps. The bundle test
fails if one of these numbers drops.

### Blind evaluation of frequency ranking

We froze 1,080 additional synthetic pairs before scoring. Each locale has 60 cases
each of deletion, insertion of a keyboard neighbor, keyboard substitution,
adjacent swap, repeated letter and deletion combined with a swap. We checked
spelling eligibility with both engines. The distribution is deliberately balanced
across error types and does not estimate their frequency in real writing.

| Source | Misspellings | First | Among the first three | Anywhere |
| --- | ---: | ---: | ---: | ---: |
| Blind ferrolex en_US | 360 | 266 | 308 | 322 |
| Blind frequency experiment en_US | 360 | 295 | 314 | 322 |
| Blind Hunspell en_US | 360 | 279 | 307 | 317 |
| Blind Lucene mode en_US | 360 | 261 | 303 | 316 |
| Blind ferrolex de_DE | 360 | 252 | 291 | 308 |
| Blind frequency experiment de_DE | 360 | 277 | 303 | 308 |
| Blind Hunspell de_DE | 360 | 271 | 302 | 306 |
| Blind Lucene mode de_DE | 360 | 244 | 288 | 303 |
| Blind ferrolex de_AT | 360 | 264 | 294 | 315 |
| Blind frequency experiment de_AT | 360 | 288 | 306 | 315 |
| Blind Hunspell de_AT | 360 | 278 | 292 | 304 |
| Blind Lucene mode de_AT | 360 | 256 | 296 | 311 |

The offline example combines the original position, edit distance with adjacent
swaps and capped log frequency. It only reorders existing suggestions. The shipped
ranking stays unchanged. On the blind set the experiment gained 84 first-place
hits and lost six. Of the 135 missing targets, 134 involved two edits.
Even perfect ordering could only reach 945/1,080 on this sample.
On the 900 single edits, the first-place score rose from 739 to 815 and
the top-three score from 848 to 877. To reproduce this subset, pass the
first 300 non-comment rows of each locale to the example.

Use the standalone tables from [ferrolex-words](https://github.com/sebastian-software/ferrolex-words/releases/tag/v0.3.0)
at revision `2435484`. German and Austrian German share a table.

```sh
cargo run --release -p ferrolex-hunspell --example frequency_rank -- \
  target/dictionaries ../ferrolex-words/frequencies tests/data/misspellings-blind.tsv
```

Use only the original 136 cases and the former holdout of 100 cases for development.
The earlier independent sample and the blind sample are reserved for evaluation.

### Two-edit search and language-specific costs

The same example prints ten experimental modes alongside the default.
All ten use the same frequency counts. The last two columns of the output
count first-place gains and losses against `frequency` on the same inputs.
We fixed the scoring rules before evaluating the two reserved samples.

| Mode | First of 1,080 | Top three | Anywhere | First of 180 double errors |
| --- | ---: | ---: | ---: | ---: |
| default | 782 | 893 | 945 | 43 |
| frequency | 860 | 923 | 945 | 45 |
| model | 868 | 922 | 945 | 45 |
| search | 891 | 971 | 1,012 | 76 |
| both | 910 | 977 | 1,012 | 88 |
| forms | 943 | 1,017 | 1,053 | 121 |
| ranked | 963 | 1,027 | 1,053 | 124 |

The `both` experiment gained 59 first-place hits and lost nine against
frequency alone. On the separate 150-case sample it went from 138 to 140
first-place hits, with three gains and one loss. These results describe the original offline experiments.

- **Model.** An ordinary edit costs eight points. Horizontal keyboard neighbors
  cost six on QWERTY or QWERTZ. Swaps and repeated letters cost four. Lower
  costs also cover English apostrophes, German umlauts and `ss` for `ß`, and
  `ph` for `f`. These weights are heuristics.
- **Search.** The example indexes dictionary roots by the first seven characters
  with up to two deletions. It checks full, case-sensitive optimal string
  alignment distance and dictionary acceptance before adding a match within
  two edits. Added words get the position weight of the third original suggestion.
  To isolate double errors, pass the last 60 rows per locale from the blind file.

The root index requires extra memory and has no deadline. It only supports
the three benchmark dictionaries with single-character flags. It conservatively
excludes roots with any restricted entry, including homonyms. It does not expand
affixes or generate new compounds. Of 134 missing double-error targets, 48
had no literal dictionary root. Case changes can also put a target beyond two
edits when a synthetic deletion removes the initial capital and the next letter
is capitalized. With root expansion alone, 68 targets across the full sample were
absent, limiting a perfect ranking to 93.7%.

### Inflected words and compounds

The `forms` mode adds a fallback to `both`. If no suggestion is within one edit,
it tries an adjacent swap followed by inserting or removing a letter. It limits
this work to alphabetic inputs of 5–16 characters. The dictionary must accept
each addition and explain it as an affixed word or a compound. We exclude
restricted stems and keep a single copy of each spelling.

This targets the known error pattern of the synthetic double-error group.
The extra search found 154 of those 180 targets, up from 113. All 33 additional
first-place hits came from this group. The separate 150-case sample stayed at
140 first-place hits. These results do not estimate the effect on other kinds
of double errors. See the [runtime and memory measurements](performance.md#experimental-search).

### Ranking the expanded list

The `ranked` mode scores the same candidates as `forms`. It caps the discovery
order penalty at two points, adds three for changing the first character and
two for changing the last, and adds one for a missing frequency count. We
chose the weights on the 236 development cases. There, first-place hits
rose from 216 to 224.

In a paired comparison against `forms`, the new ranking gained 32 first-place
hits and lost 12 across the 1,080 blind cases. The separate 150-case sample
went from 140 to 145 first-place hits. These are synthetic inputs. Both
samples have been evaluated repeatedly, so a fresh evaluation on real errors
would be useful before changing the default.

### Observed spelling errors in learner writing

We evaluated the frozen ranking from #381 with ferrolex-words v0.2.0 and
the same frequency tables as above. These samples come from language exams.
They do not estimate the error distribution of native speakers or of a
particular application. We score each distinct misspelling once, without
sentence context, against the annotated target.

| Sample | Mode | Cases | First | Top three | Anywhere |
| --- | --- | ---: | ---: | ---: | ---: |
| TOEFL-Spell | default | 2,927 | 1,990 | 2,431 | 2,633 |
| TOEFL-Spell | native Hunspell | 2,927 | 2,008 | 2,460 | 2,578 |
| TOEFL-Spell | frequency | 2,927 | 2,214 | 2,519 | 2,633 |
| TOEFL-Spell | forms | 2,927 | 2,226 | 2,538 | 2,712 |
| TOEFL-Spell | ranked | 2,927 | 2,309 | 2,605 | 2,712 |
| MERLIN | default | 1,169 | 539 | 703 | 802 |
| MERLIN | native Hunspell | 1,169 | 550 | 714 | 780 |
| MERLIN | frequency | 1,169 | 656 | 752 | 802 |
| MERLIN | forms | 1,169 | 680 | 796 | 878 |
| MERLIN | ranked | 1,169 | 728 | 826 | 878 |

The prototype found nearly all targets one edit away. The gap widens
with two or more edits. We count Unicode characters with optimal string
alignment distance, so an adjacent swap counts as one edit. The counts
describe string differences, not recorded keystrokes.

| Sample | Edits | Cases | Ranked first | Anywhere |
| --- | ---: | ---: | ---: | ---: |
| TOEFL-Spell | 1 | 2,267 | 2,044 | 2,267 |
| TOEFL-Spell | 2 | 460 | 245 | 394 |
| TOEFL-Spell | 3+ | 200 | 20 | 51 |
| MERLIN | 1 | 734 | 655 | 731 |
| MERLIN | 2 | 267 | 64 | 134 |
| MERLIN | 3+ | 168 | 9 | 13 |

Of the 291 German targets missing from the expanded lists, the dictionary
explained 174 as affixed words, 83 as simple entries and 34 as compounds.
Of 215 missing English targets, 121 were affixed and 94 were simple entries.
The swap-based fallback added only three English targets and no German
targets beyond the root index. Its gains on synthetic errors therefore
do not carry over to these samples.

#### Data and reproduction

- English uses type M from [TOEFL-Spell](https://github.com/EducationalTestingService/TOEFL-Spell)
  by Flor, Fried and Rozovskaya (2019), with the US dictionary.
- German uses the [MERLIN corpus](https://www.merlin-platform.eu/) by
  Wisniewski et al., EXMARaLDA v1.2. We select German `O_Graph` annotations
  with one original token and one TH1 correction on exactly the same span.
  The source does not identify a dictionary region. We used `de_DE`.
- Both sources use [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
  Keep downloads and derived pairs local. The script verifies both input
  hashes and writes a credited TSV under `target/`.

We keep alphabetic words with different Unicode case folds. This excludes
case-only changes and equivalent folds such as German ss and ß. We drop
ambiguous corrections and exclude either word appearing in the four existing
test files, ignoring case. This left 2,991 English and 1,356 German pairs
before dictionary checks. Native Hunspell must reject the input and accept
the target. The Rust example checks both conditions again. There is no
distance cutoff. These numbers measure ranking on eligible pairs only.

Run from the root after fetching dictionaries as described below. The native
helper uses the same pinned revision as the synthetic comparison.

```sh
curl -fsSL https://raw.githubusercontent.com/EducationalTestingService/TOEFL-Spell/252ee893b75dbf6186facf9ffda5fc4bc5dc9eca/Annotations.tsv -o target/toefl.tsv
curl -fsSL https://clarin.eurac.edu/repository/xmlui/bitstream/handle/20.500.12124/59/merlin-exmaralda-v1.2.zip -o target/merlin.zip
bash -ec 'source reference/hunspell/common.sh'
cargo xtask observed target/toefl.tsv target/merlin.zip target/dictionaries --score
FERROLEX_ERROR_BREAKDOWN=1 cargo run --release -p ferrolex-hunspell --example frequency_rank -- \
  target/dictionaries ../ferrolex-words/frequencies target/observed.tsv
```

### Wider search and keyboard distance

We used the observed errors above to investigate missing candidates. These
are follow-up measurements on known samples, not a fresh blind evaluation.
The bundled search now uses the combined indexes described here.

| Corpus | Mode | First | Top three | Anywhere |
| --- | --- | ---: | ---: | ---: |
| TOEFL-Spell | ranked | 2,309 | 2,605 | 2,712 |
| TOEFL-Spell | affix | 2,316 | 2,631 | 2,770 |
| TOEFL-Spell | multi | 2,324 | 2,639 | 2,766 |
| TOEFL-Spell | expanded | 2,328 | 2,650 | 2,809 |
| TOEFL-Spell | geometry | 2,327 | 2,645 | 2,809 |
| MERLIN | ranked | 728 | 826 | 878 |
| MERLIN | affix | 738 | 866 | 962 |
| MERLIN | multi | 742 | 846 | 920 |
| MERLIN | expanded | 745 | 878 | 997 |
| MERLIN | geometry | 743 | 879 | 997 |

- `affix` applies one prefix or suffix to flagged stems in the benchmark
  dictionaries. For inputs of 4–24 characters it checks forms within two
  edits and requires a Hunspell explanation with an affix. The experiment
  does not support flag aliases or explicit FLAG directives.
- `multi` searches roots and frequency-table words within three edits for
  inputs of 5–24 characters with no suggestion within one edit. Character
  counts filter candidates before exact distance checks. Corpus words need
  a dictionary derivation as an inflection or compound.
- `expanded` takes the union of both searches and keeps the ranked scoring
  rules. Across 4,096 observed errors it found 216 more targets, with 36
  more first-place hits. On the 1,080 synthetic cases it found 1,063 instead
  of 1,053 but first-place hits fell from 963 to 961. On the separate 150
  cases they fell from 145 to 144.
- `geometry` uses the same candidates as `expanded`. It extends horizontal
  adjacency to staggered QWERTY and QWERTZ rows. For ordinary substitutions,
  squared key-center distances in quarter-key units up to 20 cost six points,
  up to 32 cost seven, and larger or unknown distances cost eight.
  [Touch models](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/02/p194-goodman.pdf)
  can use a Gaussian likelihood around each key. Our text input lacks touch
  coordinates and device layout. The heuristic lost three first-place hits
  overall on the observed samples, which do not identify touchscreen users.

In one local release run over 360 blind cases per locale, the extra indexes
increased startup time, peak process memory and median latency. Run
`cargo xtask measure-search` with the dictionary and frequency
directories to compare modes in fresh processes.

| Locale | Setup (ms), ranked → expanded | Peak RSS (MiB) | Median query (ms) |
| --- | ---: | ---: | ---: |
| en_US | 35.7 → 46.8 | 18.3 → 23.6 | 1.05 → 1.49 |
| de_DE | 179.7 → 260.5 | 70.4 → 97.0 | 2.29 → 3.38 |
| de_AT | 173.2 → 262.3 | 72.2 → 104.7 | 4.21 → 5.81 |

### Bundle loading and bounded search

We compared the release build at `75abc00` with parallel pair indexing,
compact pair blocks and bit-parallel candidate checks. Both builds used
the same v2 bundles with pair counts on an Apple M1 Ultra. The table shows
the earlier value first.

| Locale | Load (ms) | Live heap (MiB) | Peak RSS (MiB) | Median query (ms) | p95 query (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| en_US | 61.7 → 44.6 | 20.55 → 17.28 | 24.4 → 24.4 | 1.91 → 1.52 | 3.90 → 3.04 |
| de_DE | 206.6 → 193.3 | 51.30 → 49.55 | 67.4 → 64.8 | 7.56 → 5.91 | 20.50 → 20.16 |
| de_AT | 210.7 → 195.9 | 51.53 → 49.79 | 69.1 → 67.1 | 7.49 → 6.04 | 20.57 → 19.99 |

Load time includes import and ranking tables after reading the affix and
dictionary bytes. Load and peak RSS are medians of seven fresh processes
per build after warm-up, alternating build order. The live heap counts
outstanding Rust allocations after loading, excluding the input buffers.
Reading the pair file line by line avoids retaining the whole source while
building the compact index.

Query times are medians of four runs of 150 contextual typos per locale
with no timeout. English uses EWT and JFLEG cases. Both German locales use
the same Falko and Wikipedia inputs. The slowest German queries improved
less than the median. All 450 contextual and 1,080 single-word suggestion
lists matched in full, including order. With a time limit, faster searches
can reach additional candidates before the deadline.

### Reusing candidates across contexts

Ranked dictionaries retain up to 1,024 exact, case-sensitive misspellings
and their complete candidate lists in memory. The oldest entry leaves first.
Dropping the dictionary releases the cache. Lists over 512 candidates or
8 KiB of word bytes bypass it. The cache stores no neighbors. Each request
scores the candidates again with the current context. While checking related
edits for a new typo, the engine also reuses compound prefix checks within
that request. Plain imports and Lucene mode bypass both optimizations.

We replayed the same 150 contextual inputs per locale as above, then
repeated them without neighbors in the same process. Each cell shows
the median of three release runs, alternating build order, with no timeout.
The baseline is the implementation merged in #398. The repeat pass
measures reuse within the cache capacity. Real workloads depend on how
often the same typo recurs.

| Locale | First pass median (ms) | First pass p95 (ms) | Repeat median (µs) | Added live heap (KiB) |
| --- | ---: | ---: | ---: | ---: |
| en_US | 1.53 → 1.53 | 3.07 → 2.91 | 1,508 → 28 | 252 |
| de_DE | 6.03 → 6.07 | 19.99 → 18.82 | 6,026 → 36 | 108 |
| de_AT | 6.12 → 5.91 | 20.48 → 17.71 | 6,001 → 35 | 105 |

Heap growth measures outstanding Rust allocations after the first pass
relative to a warmed dictionary in a separate run. It excludes allocator
overhead. All 1,530 lists retained the same candidates.

### Indexing character sequences for first requests

When loading a ranked bundle, Ferrolex builds an inverted index of one-,
two- and three-character sequences in case-folded roots. Each root occurs
once per sequence. Each occurrence in the input contributes one point to
every listed root. This gives the same score as scanning the roots. The
original prefix bonus, tie order and affix expansion still apply. The engine
scans small, oversized and unusually diverse sections as before.

We repeated the 150-input first pass above against `46c5abd` using three
alternating release runs per locale. The table shows medians across runs.
The heap measurement covers live Rust allocations just after loading.
It includes the entry cache that the baseline builds on demand.

| Locale | Median (ms) | p95 (ms) | Load (ms) | Live heap (MiB) |
| --- | ---: | ---: | ---: | ---: |
| en_US | 1.49 → 1.04 | 2.71 → 2.21 | 44 → 58 | 17.3 → 25.9 |
| de_DE | 5.92 → 4.48 | 17.79 → 15.70 | 188 → 273 | 49.6 → 87.3 |
| de_AT | 5.65 → 4.39 | 16.69 → 15.36 | 185 → 271 | 49.8 → 88.7 |

All 450 contextual and 1,080 single-word lists matched in full, including
order, without a timeout. The extra setup favors long-lived dictionaries.
Applications that load a dictionary for a single request can take longer overall.

### Short candidate keys

The modification search tracks candidates it has already tried. Compound
checks also remember which prefixes can start a compound. Both tables now
store keys of up to 16 nonzero Latin-1 characters inline. Longer keys,
NULs and characters outside Latin-1 use the original full-character keys.
The tables live for one search or batch of related edits.

We repeated the contextual first pass against `4ba6642` with 150 inputs
per locale, alternating build order over four release runs without a time
limit. The table shows medians across runs. All 1,530 comparison lists
matched in full, including order.

| Locale | Median (ms) | p95 (ms) |
| --- | ---: | ---: |
| en_US | 1.08 → 1.04 | 2.35 → 2.31 |
| de_DE | 4.30 → 4.03 | 15.47 → 13.97 |
| de_AT | 4.12 → 3.83 | 15.04 → 12.91 |

### Rejecting impossible compound starts

Ranked dictionaries with compound flags can rule out all splits of a
candidate at once. A Bloom filter records up to eight initial characters
of possible first parts, accounting for characters a permitted suffix can
remove. A match still requires the regular compound checks. Candidates
that might start with a prefix use those checks directly. Dictionaries
with unsupported affix chains or boundary changes skip the filter.

The same 150 contextual inputs per locale were replayed against `038d762`
without timeouts. Values are medians of four alternating release runs.
Heap growth counts additional live Rust allocations after loading.

| Locale | Median (ms) | p95 (ms) | Load (ms) | Added heap (KiB) |
| --- | ---: | ---: | ---: | ---: |
| de_DE | 4.67 → 3.40 | 17.05 → 12.28 | 306 → 330 | 15.5 |
| de_AT | 4.53 → 3.26 | 17.66 → 11.83 | 330 → 371 | 15.6 |
| en_US | 1.14 → 1.15 | 2.50 → 2.71 | 64 → 64 | 0 |

The English bundle has no applicable compound flags. Its run showed a
small slowdown. All 1,530 comparison lists and 150 additional synthetic
German compound queries matched in full, including order. The extra queries
combined dictionary parts and removed or swapped letters. They check
equivalence, not linguistic quality.

### Skipping uncompetitive roots and impossible edits

The indexed search compares eight score bounds at a time against the
lowest score in the full queue. The bounds include room for a prefix bonus
when the initial characters match. Equal scores remain eligible. The
swap-and-edit fallback also reuses a character buffer and stops trying later
edits when they would preserve an impossible lowercase prefix. It bypasses
this shortcut when cleaning, case variants or word breaks could matter.

We replayed 150 contextual typos per locale against `567ffeb` without a
timeout. Values are medians across four alternating release runs. The
initial-character index added less than 0.6 MiB of live heap per dictionary.

| Locale | Median (ms) | p95 (ms) |
| --- | ---: | ---: |
| de_DE | 3.05 → 2.80 | 10.81 → 10.47 |
| de_AT | 3.09 → 2.76 | 10.90 → 10.43 |
| en_US | 1.04 → 0.94 | 2.20 → 1.80 |

All 2,118 ordered lists matched. The comparison covered the usual 1,530
queries, 150 synthetic German compounds and 438 additional queries with
swaps and deletions, including case variants and inputs with ß and ü.

### Reusing prefix checks and scanning affix masks

Insertion and replacement at the same position share the prefix through
the changed letter. The insertion pass records which of the first 128
`TRY` positions have possible prefixes. Replacement visits those positions
in order and checks any remaining letters individually. Both passes check
the rest of the candidate independently. The affix search stores parity
masks separately from form metadata and tests eight masks at a time
before reconstructing any surviving spellings.

The table compares the same 150 contextual typos per locale against
`b995673` without timeouts. Each value is the median of four alternating
release runs. The extra live Rust heap after loading was about 34 KiB
per German dictionary and 4 KiB for English.

| Locale | Median (ms) | p95 (ms) |
| --- | ---: | ---: |
| de_DE | 3.42 → 3.06 | 13.25 → 12.49 |
| de_AT | 2.93 → 2.74 | 10.89 → 9.17 |
| en_US | 1.02 → 0.97 | 2.19 → 2.11 |

All 2,118 ordered lists from the preceding comparison matched. Repeated
queries served by the candidate cache saw little change.

### Reusing character positions when scoring guesses

For inputs of up to 32 Latin-1 characters, the generator builds a bit mask
per character. It reuses these masks to count matching substrings and
compute the longest common subsequence across guesses. Longer inputs and
other alphabets keep the scalar implementation. Substring scoring also
falls back when the guess exceeds 32 characters.

The same 150 contextual typos per locale ran without timeouts against
`ab48a68` and the new scorer. Each entry is the median of four alternating
local release runs, excluding dictionary loading and repeat queries.

| Locale | Median (ms) | p95 (ms) |
| --- | ---: | ---: |
| de_DE | 2.91 → 2.55 | 15.53 → 9.33 |
| de_AT | 3.05 → 2.69 | 23.98 → 24.87 |
| en_US | 0.95 → 0.81 | 2.06 → 1.84 |

Median latency fell for all three dictionaries. The Austrian German p95
increased by about 4%. All 2,118 ordered suggestion lists matched the
baseline. Repeat queries saw little change.

### Adding frequent n-gram hits in parallel

When a sequence occurs in at least one eighth of the roots of a given
length, the index replaces its list of root IDs with one byte per root.
Adding the row to the scores uses consecutive memory accesses. The local
ARM64 release build emitted NEON additions over 16 bytes at a time.
Rarer sequences keep their lists of IDs. A later step
[replaced the bytes with bits](#storing-one-bit-per-root-in-the-index).

We compared eight alternating local release runs per version against
`d1243c0` using the same 150 contextual typos per locale without timeouts.
The table shows the median first-pass latency across runs and the change
in live Rust allocations after loading.

| Locale | Median (ms) | Added heap (KiB) |
| --- | ---: | ---: |
| de_DE | 2.55 → 2.38 | 262 |
| de_AT | 2.36 → 2.23 | 291 |
| en_US | 0.824 → 0.785 | 131 |

All 2,118 ordered lists matched. Repeat queries saw little change.
German p95 varied widely between runs, so these results do not establish
a speedup for the slowest requests.

### Reusing compound boundaries during insertions

The insertion pass moves from left to right. At each position, all trial
letters share the same completed compound parts. The search remembers
reachable boundaries in that unchanged prefix and checks the unfinished
part for each letter. The boundary list lives only for that insertion pass.

On the 150 synthetic German compound queries, median latency dropped from
3.70 to 3.31 ms compared with `6a40fb2`. Each of four alternating local
release runs favored the new search. The mixed contextual sets of 150
typos per locale changed little (de_DE 2.26 to 2.24 ms, de_AT 2.13 to
2.15 ms, en_US 0.77 to 0.75 ms). All 2,118 ordered lists matched without
timeouts. Live Rust allocations after dictionary loading were unchanged.

### Ruling out impossible endings and sharing work between forms

An edit leaves the rest of the word unchanged. Before trying edits, the
search now finds the longest part at the end of the input with which a
correct word could end. It considers entries, suffixes, prefixes and compound
parts, and skips every edit that would keep an impossible ending. Candidates
that remain first go through one pass over the affix texts. It rejects a word
when no combination of affixes leads to an entry, before any flags or
conditions are checked. Both checks can let impossible words through, but
never reject a correct one. Dictionaries with directives that change letters
at the boundaries of compounds, and a few others, do without the check of
endings.

The entries of each length are now sorted. Those with a common beginning are
next to each other, so the index knows the exact score of every entry
without comparing beginnings one by one. The search first counts scores to
find the one that 100 roots reach, and then collects only those. If the last
of them are homonyms, it repeats the search in the order of the dictionary
to keep the same ones. A [later step](#storing-one-bit-per-root-in-the-index)
avoids most of these repetitions.

The search for inflected forms groups them by their first seven letters. It
looks up similar groups and aligns the common beginning only once. This
replaces the masks from an earlier step. The edit cost of the ranking no
longer allocates memory for ordinary words.

We compared 550 queries per locale against `c79a674` without timeouts,
alternating the build order over four local release runs. They are the 150
contextual typos from the previous steps and 400 typos from the
[independent sources](core-ranking.md). The table uses the fastest of the four runs for each
query and for loading, because other programs were using the machine. It
cannot be compared directly with the medians in the previous tables.

| Locale | Median (ms) | p95 (ms) | Load (ms) | Live heap (MB) |
| --- | ---: | ---: | ---: | ---: |
| de_DE | 1.63 → 0.56 | 4.15 → 1.68 | 293 → 216 | 92.5 → 93.7 |
| de_AT | 1.60 → 0.56 | 4.16 → 1.73 | 291 → 215 | 94.0 → 94.8 |
| en_US | 0.60 → 0.22 | 1.09 → 0.50 | 59 → 44 | 27.4 → 29.2 |

On the 150 synthetic German compound queries, median latency dropped from
2.81 to 1.02 ms. The new indexes take longer to build, but loading now builds
them on several threads while it reads the ranking data. In return, the peak
memory grew by 19 to 27 MB for the German dictionaries and by 11 MB for
en_US. Without threads, loading a German dictionary takes about a third
longer than before.

All 11,660 ordered lists matched. They cover the queries above, the
comparison lists from the previous steps, 150 synthetic German compounds and
9,542 queries with typos from the independent sources, where both German
dictionaries share the same typos. Random tests with small dictionaries
compare the search with and without these shortcuts.

### Reading the text around an edit only once

Most candidates of a search share almost all of their text. Before trying edits,
the search now reads the word once from both sides. For each position, it notes
which entries and affixes can still go on there, so that it only has to look at
the new letter to reject an insertion or a replacement. It also notes how the
stem can begin and end around the edit once affixes are removed, and where
complete compound parts end. For most edits, only a few combinations of these
beginnings and endings are left to look up. This matters because almost all of
them fail: for 3,155 German typos, the search checked about 880 word parts per
query, and 4 of them were real. Edits where an affix can overlap the changed
letters still go through the complete check.

The filter that rejects unknown words uses four bits per word instead of two,
in the same amount of memory. The similarity search collects the roots that can
reach the best scores in a list and sorts it once, and adds the rows of four
frequent sequences to the scores in one pass. The ranking prepares the letters
of the typo once for all candidates and first aligns words close to the
diagonal. It repeats the alignment in full if the result does not rule out a
cheaper one.

We compared the same 550 queries per locale against `bfe7b5f` in the same way
as in the previous step.

| Locale | Median (ms) | p95 (ms) | Instructions per query (million) |
| --- | ---: | ---: | ---: |
| de_DE | 0.63 → 0.46 | 1.83 → 0.93 | 7.6 → 4.9 |
| de_AT | 0.66 → 0.46 | 1.93 → 0.96 | 7.6 → 5.0 |
| en_US | 0.25 → 0.19 | 0.56 → 0.47 | 3.0 → 2.2 |

On the 150 synthetic German compound queries, median latency dropped from
0.99 to 0.55 ms. For 120 typos each, it dropped from 4.4 to 3.5 ms with the
Hungarian dictionary and from 5.9 to 3.0 ms with the Arabic one, both without
ranking. Loading time and live heap did not change.

All 11,660 ordered lists from the previous step matched, and so did the 240
Hungarian and Arabic ones. Random tests check that no edit to a correct word is
rejected and that the shared text leads to the same roots as a fresh check.

Two other ideas did not pay off. Counting single letters only for the roots
that could still make it took more instructions than adding their rows. Rows
for sequences in at least one sixteenth of the roots saved 1 to 2% of the
instructions, but were not faster and needed 5 to 9 MB more memory.

### Storing one bit per root in the index

For frequent sequences, the index now stores one bit instead of one byte per
root. The bits are arranged so that shifts and masks turn them into numbers.
Vector instructions do this for many roots at once and add the rows up in
fields of two, four and eight bits. With an eighth of the memory to read, rows
pay off for sequences in at least 1/32 of the roots instead of 1/8. Lower limits
saved at most another 0.4% of the instructions and needed 2 to 6 MB more
memory for German.

The search also does less work around the index. It skips blocks of 64 roots if
none of them has a good enough score, and it looks up the roots with the same
first two letters in a table. The entries keep the IDs of their flag sets, so
that nothing has to be decoded. The affixes that occur in the typo are collected
once per query instead of for each of the 100 best roots.

Sometimes only some homonyms of a root have a place among these 100. This
happened in 8% of the German searches, and each of them was repeated in the
order of the dictionary to find out which homonyms Lucene keeps. The search
now continues with all of them and is only repeated if it comes to a word
that not all choices lead to. That was the case in fewer than 0.2% of the
searches.

We compared the same 550 queries per locale against `6b26aa6`, this time with
eight alternating runs. The table uses the fastest run for each query. The
machine was busy with other programs, so the first values differ slightly from
those in the previous table.

| Locale | Median (ms) | p95 (ms) | Instructions per query (million) | Live heap (MB) |
| --- | ---: | ---: | ---: | ---: |
| de_DE | 0.47 → 0.37 | 0.95 → 0.74 | 4.9 → 4.0 | 93.7 → 89.9 |
| de_AT | 0.47 → 0.37 | 0.96 → 0.74 | 5.0 → 4.1 | 94.8 → 90.9 |
| en_US | 0.17 → 0.14 | 0.44 → 0.41 | 2.2 → 1.8 | 29.2 → 28.7 |

On the 150 synthetic German compound queries, median latency dropped from
0.57 to 0.47 ms. For 120 Arabic typos without ranking, it dropped from 3.2 to
2.1 ms. The times for 120 Hungarian ones varied too much to tell. Loading time
did not change noticeably.

All 11,660 ordered lists from the previous steps matched, and so did the 240
Hungarian and Arabic ones. Random tests compare the suggestions with and
without the index for dictionaries with many homonyms.

### Scoring candidates in the ranking with less work

After the search, the ranking adds roots, forms and corpus words within two or
three edits of the typo and scores all of them. Most of this time went into
comparing words, so these comparisons now share more and stop sooner.

Roots and forms with one affix are now in one index, sorted by their first
seven letters. The alignment with the typo continues from one beginning to the
next where they share letters. The index no longer stores each form. It keeps
the entry and a list of affix rules that many entries share, which saves about
11 MB for German. The part of an entry after its beginning is aligned once for
all its suffixes.

The search for words with three edits compares a summary of the letters of each
word with that of the typo. One count per word is now enough, because the
longer of two words always has more letters that the other one lacks. Words
that pass must also begin alike before the search reads their text. Roots
without restricting flags are accepted without the full spelling check.

The edit costs of each letter in the typo are now in a table. Equal letters at
both ends of the words are aligned without a search, except where another
alignment could be cheaper, as with doubled letters or `ss` and `ß`.

We compared the same 550 queries per locale against `2784a7d` in the same way
as in the previous step. The load on the machine varied, so only compare the
values within a row.

| Locale | Median (ms) | p95 (ms) | Instructions per query (million) | Live heap (MB) |
| --- | ---: | ---: | ---: | ---: |
| de_DE | 0.40 → 0.33 | 0.79 → 0.70 | 4.0 → 3.6 | 89.9 → 78.4 |
| de_AT | 0.35 → 0.28 | 0.69 → 0.58 | 4.1 → 3.6 | 90.9 → 79.4 |
| en_US | 0.14 → 0.12 | 0.43 → 0.33 | 1.8 → 1.5 | 28.7 → 28.8 |

On the 150 synthetic German compound queries, median latency dropped from
0.44 to 0.39 ms. Loading time did not change noticeably.

All 11,660 ordered lists from the previous steps matched. Tests compare the
shared index and the filters with exhaustive searches, and the shortcuts for
edit costs with complete alignments.

### Rejecting impossible edits with less work

Almost all edits lead to a text that is not a word. The search now tries fewer
of them and needs less time to reject one.

The parts of a German compound need different flags at its beginning, middle
and end. The filter that rejects unknown parts now knows the possible entries
for each of these places and only follows affixes that are allowed there.
Before it looks up all the ways in which a stem can end, it checks whether any
entry begins like the text that they have in common. A query now remembers
the roots of parts at all three places, not only at the beginning.

For each position in the typo, the search used to look up every possible
beginning with every new letter. A table now tells which letters can follow a
beginning, so one lookup answers this for all letters.

Different edits can lead to the same text, for example if a letter is doubled
before or after itself. The search now skips such edits when an earlier one
already covered them. The similarity search keeps its guesses in one buffer
instead of allocating each of them, and sorts them by a number that contains
the score and the first letters.

The index of word beginnings was built when a query first needed it. This made
the first query slow, especially for German. Loading now builds this index in
parallel with the others.

We compared the same 550 queries per locale against `d21ced4` in the same way
as in the previous step.

| Locale | Median (ms) | p95 (ms) | Instructions per query (million) | Live heap (MB) |
| --- | ---: | ---: | ---: | ---: |
| de_DE | 0.28 → 0.23 | 0.59 → 0.47 | 3.6 → 2.4 | 78.4 → 84.0 |
| de_AT | 0.27 → 0.23 | 0.56 → 0.47 | 3.6 → 2.5 | 79.4 → 85.1 |
| en_US | 0.11 → 0.10 | 0.31 → 0.29 | 1.5 → 1.3 | 28.8 → 29.4 |

The first query after loading dropped from 20 to 0.3 ms for German and from
5.3 to 0.2 ms for English. Loading time did not change noticeably. About half
of the additional memory is the index that is now built earlier, and the new
tables take the rest. The peak memory while loading grew by 16 to 27 MB for the
German dictionaries and did not change noticeably for en_US.

On the 150 synthetic German compound queries, median latency dropped from
0.31 to 0.26 ms. For 120 Hungarian typos without ranking, it dropped from 3.1
to 2.4 ms. The times for the 120 Arabic ones did not change.

All 11,660 ordered lists from the previous steps matched, and so did the 240
Hungarian and Arabic ones. Random tests compare the filter for compound parts
and the remembered roots with fresh checks. Other tests make sure that the
search still finds words that several edits lead to.

Two other ideas did not pay off. A table of letters without shared places
needed four times as much memory and was not faster. Checking the flags of an
entry before the conditions of its affixes saved only 0.4% of the
instructions.

### Trying fewer candidates in the ranking

The ranking searches its own indexes for more candidates and checks each of
them against the dictionary. In our samples, all roots passed this check, and
about 40% of the derived forms failed it. Both now cost less.

Loading checks the roots once, in four threads, and keeps only the correct
ones. A query no longer checks them.

The affix index ignored the conditions of affix rules, for example that a rule
only applies after certain letters. It now leaves out forms whose condition is
not met, and forms of entries that are only allowed in compounds. It keeps a
form that starts with the text of a prefix rule, because another entry with
that prefix can make it correct.

Edits of a candidate now go through the same filter as the edits of the main
search before the dictionary checks them. Before the ranking accepts a derived
form, it only asks whether the word is a form of an entry and no longer
collects all parts of its analysis.

The [grouped choice](native-choice.md) of the first suggestion for de_DE and
it_IT now compares words with the quick alignment of the other steps. It only
removes accents and compares again if one of the words has any. We have since
removed this step.

We compared the same 550 queries per locale against `2b96637` in the same way
as in the previous step.

| Locale | Median (ms) | p95 (ms) | Instructions per query (million) | Live heap (MB) |
| --- | ---: | ---: | ---: | ---: |
| de_DE | 0.26 → 0.24 | 0.54 → 0.46 | 2.6 → 2.2 | 84.0 → 79.3 |
| de_AT | 0.26 → 0.24 | 0.52 → 0.46 | 2.5 → 2.1 | 85.1 → 80.3 |
| en_US | 0.11 → 0.11 | 0.34 → 0.28 | 1.3 → 1.1 | 29.4 → 27.5 |

Slow queries gain the most. Among the German typos of the ordered lists below,
the slowest query dropped from 3.7 to 2.1 ms. On the 150 synthetic German
compound queries, median latency dropped from 0.29 to 0.27 ms and the slowest
query from 8.1 to 1.1 ms. Loading time and the peak memory while loading did
not change noticeably.

The lists changed slightly. In 79 of the 11,660 ordered lists, capitalized
words such as "Lees", "Mares", "Poste" and "Herze" disappeared. They are
correct for other reasons, but the ranking had only found them through an affix
rule whose condition was not met. No list gained a word, no first suggestion
changed, and the hit rates for the first 1, 3, 5 and 10 suggestions stayed the
same. The 240 Hungarian and Arabic lists without ranking matched.

Two other ideas did not pay off. A smaller alignment for the error model saved
2% of the instructions and no time. Checking all derived forms while loading
would take half a second of processor time for German.

### Learning from observed spelling errors

The offline experiment reranks the first ten candidates from `expanded`.
It leaves the engine unchanged. With five-fold cross-validation, the learned
error features added 120 first-place hits beyond reweighting the other signals.
The combined gain over `expanded` was 166 hits (227 gains and 61 losses).

| Sample | Cases | Expanded first | Signals first | Errors first | Errors top three |
| --- | ---: | ---: | ---: | ---: | ---: |
| TOEFL-Spell | 2,927 | 2,328 | 2,364 | 2,463 | 2,710 |
| MERLIN | 1,169 | 745 | 755 | 776 | 920 |
| Synthetic en_US | 360 | 330 | 323 | 335 | 354 |
| Synthetic de_DE | 360 | 310 | 309 | 321 | 344 |
| Synthetic de_AT | 360 | 321 | 315 | 319 | 342 |

Both models fit a softmax over each candidate list for eight passes with a
fixed shuffle seed. The signals model uses reciprocal rank, log frequency,
missing frequency, weighted edit cost and mismatches at either end. The
errors model adds counts of insertions, omissions, substitutions and adjacent
swaps plus their specific letter changes. It traces one minimum-cost alignment
from candidate to input. Equally short alignments can imply different errors.
A missing target contributes a miss but no training update.

Within each observed corpus, all variants of a case-folded correction go in
the same fold. Each model trains on the other four folds. This measures
transfer to other words within known corpora. It does not separate authors.
For the synthetic rows we train on the full observed corpus for the language
and reject overlap with training words. The German model loses two first
places on Austrian German. The synthetic rows were used for earlier search
experiments, so their results are a transfer check on this reranker.

After preparing the observed pairs above, run these commands from the root.
Keep exported lists local with the source data. The TSV starts with locale,
input and target, followed by triples of candidate, frequency count and edit
cost. A count of one denotes a missing frequency.

```sh
cargo build --release -p ferrolex-hunspell --example frequency_rank
for file in target/observed.tsv tests/data/misspellings-blind.tsv; do
  FERROLEX_EXPORT_CANDIDATES=1 target/release/examples/frequency_rank \
    target/dictionaries ../ferrolex-words/frequencies "$file" > "target/$(basename "$file").candidates"
done
cargo xtask learn target/observed.tsv.candidates
cargo xtask learn target/observed.tsv.candidates --test target/misspellings-blind.tsv.candidates
cargo test --manifest-path tools/Cargo.toml learn::
```

### Version 2 ranking

The second model adds three signals to the original ten. It counts matching
characters at the beginning and end of the lowercased words, dividing each
count by the input length. It also counts aligned substitutions between
vowels (`aeiouyäöü`). The trainer fits these features with AdaGrad and
averages the resulting coefficients with the original model, using zero
for missing features. This keeps inference to one alignment per candidate.

Training on learner essays alone improved the observed results but lost
32 first choices on synthetic typing mistakes. We added up to two generated
errors per observed target, pairing a length-changing edit with a swap or
substitution. The generator excludes the existing evaluation vocabulary.
After dictionary checks, 5,036 generated lists remained. Within each fold,
only generated rows whose correction appears in training can contribute.
All measurements below use the original candidate lists, without a timeout.

| Sample | Cases | First v1 | First v2 | Top three v1 | Top three v2 |
| --- | ---: | ---: | ---: | ---: | ---: |
| TOEFL-Spell | 2,927 | 2,463 | 2,480 | 2,710 | 2,715 |
| MERLIN | 1,169 | 776 | 786 | 920 | 922 |
| Synthetic en_US | 360 | 335 | 336 | 354 | 354 |
| Synthetic de_DE | 360 | 321 | 321 | 344 | 344 |
| Synthetic de_AT | 360 | 319 | 320 | 342 | 345 |

We used grouped five-fold cross-validation for observed errors and trained
on all observed targets for synthetic evaluation. Both sets informed model
selection. Treat these as development results. On the separate 150-case
sample, first choices rose from 142 to 144.

After exporting observed and synthetic lists above, run these commands
from the repository root with the same v0.2.0 dictionary files used in
the original experiment. Keep the generated data local with its credits.

```sh
cargo xtask augment target/observed.tsv > target/augmented.tsv
FERROLEX_AUGMENT=1 FERROLEX_EXPORT_CANDIDATES=1 cargo run --release \
  -p ferrolex-hunspell --example frequency_rank -- target/dictionaries \
  ../ferrolex-words/frequencies target/augmented.tsv > target/augmented.candidates
cargo xtask learn target/observed.tsv.candidates --augment target/augmented.candidates
cargo xtask learn target/observed.tsv.candidates --augment target/augmented.candidates \
  --version 2 --test target/misspellings-blind.tsv.candidates \
  --export target/models-v2 --reference target/trained-v2.order
cargo run --release -p ferrolex-suggest --example replay -- \
  target/models-v2 target/misspellings-blind.tsv.candidates > target/rust-v2.order
cmp target/trained-v2.order target/rust-v2.order
```

### Repeated keystrokes in German

German v2 adds 1.5 to a candidate's score if removing one adjacent
duplicate character from the lowercase input yields that candidate.
This is a fixed inference adjustment. Training and model files stay unchanged.
On 4,794 German contextual examples from Falko and Wikipedia, first-place
hits rose from 3,975 to 3,986 while top-three hits fell from 4,458 to 4,457.
We used these examples to compare weights, so this is a tuning result.
On MERLIN, five-fold first-place hits rose from 787 to 790 out of 1,169.
The two German bundles gained two first-place hits each on the 360-case
synthetic lists. English ordering stayed unchanged.

### Words that were written as one

The spelling errors used for training have single words as targets. The models
therefore learned that a missing space is never right, with a weight of
-4.6 in English and about -2 in German and Italian. With ranking data, `ofcourse`
gave `course` before `of course`, and none of 40 English phrases came first.

For v2 models, the count of a phrase is now the count of its word pair. The learned
weight of the space does not apply if the pair table has the pair, and cannot be less
than -2.5 otherwise. With context, the previous word is compared with the first word
of the phrase and the next word with the last one.

These first places compare the bundles before and after this change and the next one.
The external pairs come from the corpora of the
[external reserve](external-reserve.md), without words from the training data.

| Sample | Locale | Pairs | Before | After | Won | Lost |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| External phrases | en_US | 485 | 42 | 307 | 265 | 0 |
| External phrases | de_DE | 569 | 181 | 244 | 63 | 0 |
| External phrases | it_IT | 212 | 93 | 115 | 22 | 0 |
| External words | en_US | 1,125 | 949 | 945 | 0 | 4 |
| External words | de_DE | 7,762 | 5,017 | 5,013 | 0 | 4 |
| External words | it_IT | 820 | 609 | 608 | 0 | 1 |

Most of the losses are open to debate, such as `he can` instead of `can` for `hecan`.
The space weights were chosen on these pairs, so this is a development result.
English searches execute 0.7% more instructions, German ones the same number.

Model files stay unchanged. Exported candidate lists contain no pair counts, so the
trainer applies the lower limit to all phrases with a count of one.

### Phrases that Hunspell does not find

Hunspell only splits a word if it finds nothing better, and keeps its case. About half
of the external German phrases were therefore missing: `zumbeispiel` did not give
`zum Beispiel`, since the noun needs a capital letter. The bundles for US English,
German and Austrian German now try every position themselves. A split needs one of these:

- a pair that the pair table knows,
- a capital letter after a small one, as in `derSchule`,
- two words with at least two letters from the frequency table. Those with up to three
  letters need a count of 30, because the rarer ones often are endings. One of the
  words can also be missing from the table if it has seven letters or more, which
  mostly are compounds.

Both words have to be correct, and `NOSUGGEST` words never appear. That is why `nagut`
still does not give `na gut`: the German dictionary marks `na` this way.

Some second words are correct with and without a capital letter. The list then has
both phrases. The noun comes first after words such as `jedes`, `zum` or `mein`, and
after `zu` unless it is an infinitive. It comes second after pronouns. In all other
cases, the pair table tells whether the word is more common after articles or after
pronouns. In 460,000 such places in Tatoeba sentences, this rule is right in 92%,
while always keeping the small letter is right in 71%.

A capital letter in the middle also changes the score in German and English. The space
there gets a weight of at least 2, unless only one letter precedes it, since `hAus` is
a late shift key. The case of the second word no longer counts as an error, nor does
that of the first one in English, so `ilove` gives `I love`.

These first places compare the v0.6.0 bundles before and after this change:

| Sample | Locale | Pairs | Before | After | Won | Lost |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| External phrases | en_US | 485 | 307 | 329 | 22 | 0 |
| External phrases | de_DE | 569 | 244 | 278 | 34 | 0 |
| External words | en_US | 1,125 | 945 | 941 | 0 | 4 |
| External words | de_DE | 7,762 | 5,013 | 5,010 | 0 | 3 |
| Neighbors in Tatoeba | en_US | 4,000 | 3,437 | 3,556 | 119 | 0 |
| Neighbors in Tatoeba | de_DE | 4,000 | 2,650 | 3,477 | 847 | 20 |

The last two rows join random neighboring words of a sentence, with a small letter in
the middle. The pair table comes from the same corpus, so they only show what is
possible with known pairs. Of the external German phrases, 322 instead of 272 are now
in the list. Most of the others are contractions such as `gibts`. The typos of
ferrolex-words lose one first place: `middlewear` gives `middle wear` before
`middleware`. A weight below -2.5 would avoid this, but lose correct phrases such as
`is aloof`.

A stray capital letter within 5,667 common words costs six of them their first place.
A weight of 4 would win more phrases, but cost 29 such words. Polish would lose 141 of
1,200 already with a weight of 2, so other languages do not use it. German searches
execute 1.0% more instructions, and English ones 0.8%.

### Swapped first letters

A different first letter lowers the score, which is right for most errors. A swap of
the first two letters always changes the first letter, so v2 does not apply this
weight there. `eblow` now gives `below` before `elbow`. The rule won 11 and lost no
first places on 7,998 synthetic pairs, and lost one of 9,707 external words. A
general bonus for swaps helped synthetic errors, but lost more in real German
texts than it won, and so did a smaller penalty for rare words.

### Widening the v2 shortlist

The v2 ranker now scores up to 24 candidates. On the 4,096 observed cases,
16 candidates recovered four more first choices and nine more top-three
hits than 10. Using 24 recovered another five top-three hits. Raising the
limit to 40 gave no further gains on those cases. Longer lists cost up to
14 extra frequency lookups and alignments per query at the new limit.

| Sample | First, 10 | First, 24 | Top three, 10 | Top three, 24 |
| --- | ---: | ---: | ---: | ---: |
| TOEFL-Spell | 2,480 | 2,483 | 2,715 | 2,721 |
| MERLIN | 786 | 787 | 922 | 930 |
| Synthetic, all locales | 977 | 979 | 1,043 | 1,047 |
| Separate sample | 144 | 144 | 148 | 148 |

To reproduce the wider evaluation, set `FERROLEX_WIDE_EXPORT=1` alongside
`FERROLEX_EXPORT_CANDIDATES=1` when exporting the observed and test lists.
Run the same trainer and replay commands above. Training still uses only
the first 10 candidates in each list, so the model files stay unchanged.

### Ranking with neighboring words

If your application has counts of adjacent word pairs, pass the previous
and next token to `suggest_ranked_with_context`. Use `None` at sentence
boundaries. For example, a high count for "train station" can favor
"train" over "rain" before "station".

```rust
# use ferrolex::{LearnedRanker, Suggester};
# fn example(suggester: &Suggester<'_>, model: &LearnedRanker) {
let suggestions = suggester.suggest_ranked_with_context(
    "traiin", model, |_| 1, Some("the"), Some("station"),
    |a, b| match (a, b) {
        ("train", "station") => 32,
        _ => 0,
    },
);
# }
```

For an existing unranked list, use `LearnedRanker::rerank_with_context`.
By default both methods add 0.75 × log₂(1 + count) for each side before truncation.
The callbacks receive lowercase keys with straight apostrophes. Models of
version 2 also ask for the two words of a suggested phrase. Missing
pairs contribute zero. Use counts from a comparable corpus or document.
The weight depends on count scale. Ferrolex ships no pair table and does
not collect text. Existing single-word calls keep their original scores.

On 1,169 MERLIN errors, the Python evaluation improved first choices from
787 to 812 and top-three hits from 930 to 942. We chose the weight on
this sample, so these are development results. The spelling model uses
five folds grouped by target. For each typo and correction, we take the
first annotated occurrence in sorted archive order and count adjacent
alphabetic tokens in the original text of all other German documents.
The TOEFL-Spell list lacks the surrounding text for an equivalent test.

Run this after exporting the wider observed lists and training examples
above with the same MERLIN archive used by `cargo xtask observed`.

```sh
cargo xtask context target/merlin.zip \
  target/observed.tsv.candidates target/augmented.candidates
```

### Calibrating Tatoeba counts

For manual ranking outside a bundle, when both callbacks use the matching `*.freq.tsv` and `*.pairs.tsv` tables
from ferrolex-words, call `model.with_tatoeba_context()` when loading the
model. This selects the calibration from the model language. Keep the
default for counts from a small collection of similar documents.

Common words appear in many pairs by chance. For each neighbor, the
calibrated score adds `weight × log₂(1 + pairs × scale / (scale + frequency))`.
English uses weight 0.25 and scale 100. German uses weight 0.75 and scale
10. The scale is the candidate frequency that halves the effective pair
count. Missing pairs add zero. Single-word calls are unchanged.

First choices with the December 2026 Tatoeba tables from ferrolex-words
commit `de8bfe9` are shown below. These samples informed parameter selection.

| Sample | Cases | Single word | Raw pairs | Calibrated |
| --- | ---: | ---: | ---: | ---: |
| German MERLIN | 1,169 | 787 | 798 | 803 |
| English Wikipedia edits | 121 | 110 | 106 | 110 |
| German simulated typos | 1,200 | 1,060 | 1,020 | 1,061 |
| English simulated typos | 1,200 | 1,023 | 969 | 1,030 |

For MERLIN, append `--pairs ../ferrolex-words/frequencies/de.pairs.tsv`
to the command above. Top-three hits rose from 930 with raw pairs to 940.
The English spot check used single-token edits of at most two operations
from WikiEdits-MultiGEC with unseen spellings and corrections. It shows
no first-choice gain over single words. For the simulations, we applied
one edit from `cargo xtask augment` to dictionary words in corrected Wikipedia
text, excluding training vocabulary and accepted inputs. German top-three
hits were 1,160 versus 1,161 for single words. The simulated error distribution may differ from everyday writing.

### Using the learned model in Rust

Load a model once and supply a lookup into the matching language frequency
table. The callback receives lowercase keys with straight apostrophes.
Both German locales use the German model. The crate ships no corpus data,
weights or frequency tables. Inference runs locally without Python.

```rust
use ferrolex::{LearnedRanker, Suggester};
use std::collections::HashMap;

fn first(suggester: &Suggester<'_>, model: &LearnedRanker,
         counts: &HashMap<String, u64>, input: &str) -> Option<String> {
    suggester.suggest_ranked(input, model, |key| {
        counts.get(key).copied().unwrap_or(1)
    }).words.into_iter().next()
}
```

Pass the model text to `LearnedRanker::from_tsv`. The first line holds
`ferrolex-errors-v1` and the language code separated by a tab. The second
has ten weights for rank, frequency, distance, initial and final mismatches,
unknown frequency, swap, replacement, omission and insertion. Subsequent
rows hold the intended letters, typed letters and weight, separated by tabs.
An empty field represents an insertion or omission. The `ferrolex-errors-v2`
header requires three more weights on the second line for prefix fraction,
suffix fraction and vowel substitutions, in that order.

`suggest_ranked` considers up to 10 candidates for v1 or 24 for v2 before
applying the caller's result limit. To reorder an existing list, call `model.rerank` directly.
Both paths keep ties stable and skip reranking if the input or a shortlisted
word exceeds 64 characters. The search time budget excludes reranking.
Raw imports without ranking data and Lucene mode retain their original order.

On the 1,080 synthetic cases with no search timeout, the regular Rust
search returned 782 intended words first. Reranking those lists gave 893
(305 English, 292 German, 296 Austrian German). In one local release run,
median additional ranking time ranged from 6 to 13 microseconds per input
with frequencies already in memory. The experimental expanded search
provided different lists and reached 975 with the same model. These results
do not establish accuracy on unseen real-world errors.

Run the following after exporting candidate lists above. This fits models
on the observed samples only and compares every position on synthetic data.
Keep these local artifacts with the credited source data.

```sh
cargo xtask learn target/observed.tsv.candidates \
  --test target/misspellings-blind.tsv.candidates --export target/models \
  --reference target/trained.order
cargo run --release -p ferrolex-suggest --example replay -- \
  target/models target/misspellings-blind.tsv.candidates > target/rust.order
cmp target/trained.order target/rust.order
```

### Reproducing the measurements

The samples are in `tests/data/misspellings*.tsv`. New ones have to be your own; do not
copy them from other collections. The Rust test checks the ferrolex and word list rows and prints
the correct rows and every misspelling whose intended word is not first:

```sh
scripts/fetch-dictionaries.sh target/dictionaries en_US de_DE de_AT
FERROLEX_DICTIONARIES="$PWD/target/dictionaries" \
  cargo test --release --test suggestion_quality -- --ignored --nocapture
```

CI runs it together with the [comparison with Lucene](compatibility-testing.md), which
verifies the original suggestion order with extended ranking disabled.

To measure the native Hunspell rows on the same files, run
`reference/hunspell/quality.sh target/dictionaries`. This builds Hunspell at
[5c3bd546](https://github.com/hunspell/hunspell/commit/5c3bd54650936e0546b843f0d99be7fe8033a3a8)
with a C++17 compiler and scores the full suggestion lists against the intended words.

See [multilingual ranking](multilingual-ranking.md) for the Italian and Czech pilots,
including the independent regression results and reproduction commands.

## Portuguese spelling in context

Portuguese bundles keep candidates that restore only accents or cedillas
near the front of the expansion list before applying the 24-candidate
limit. With a preceding word, the ranker also considers reduced diphthongs,
final *u* for *l*, missing consonants and letter swaps. The dictionary
still decides which candidates are valid.

On the [everyday fixtures](https://github.com/sebastian-software/ferrolex-words/pull/49)
used during development, first hits rose from 84 to 99 of 100 for Brazil
and from 91 to 92 for Portugal compared with Ferrolex 952f9ff. All 200
targets appeared in the suggestions. For *quitnada*, both *quintada* and
*quitanda* are one swap away. The intended *quitanda* still ranks second.

To replay the fixture thresholds, build the five context dictionaries
in ferrolex-words, then run the following command here.

```sh
FERROLEX_WORDS=/path/to/ferrolex-words cargo test --release -p ferrolex-hunspell --test everyday -- --ignored
```

A separate local check used Portuguese Tatoeba sentences with one
synthetic deletion, substitution or adjacent swap per example. We excluded
previously tested typo and target strings within each locale. First hits
rose from 1,433 to 1,436 of 2,000 for Brazil and from 1,520 to 1,525 for
Portugal. The first run lost four first hits. We reduced the bonuses for
*t → nt* and *er → eir* and protected the leading candidate when its pair
with the preceding word occurs at least ten times and the alternative pair
is absent. The doubled-key stress rule remains independent. This recovered
*ajustar*, *sincero*, *quartos* and *banheiro* without losing other first
hits. These cases now inform tuning and serve as regression tests.
The sentences come from the same source as the frequency tables and have
no regional filter. Only the dictionary and eligible words differ by locale.

## Spanish and French spelling in context

Spanish and French bundles with valid context tables check alternative
endings such as *-dució → -dujo* and *-als → -aux* using Hunspell's
suggestion rules. The ranker uses neighboring words, frequencies and
spelling patterns to distinguish candidates. For example, *las sábanas*
supports restoring both the accent and the b in *savanas*. French
corrections after *tu* preserve an existing *-es* ending when deciding
whether to boost a letter swap.

The everyday test above uses the same five dictionaries. Compared with
c6e6198, Spanish and French each moved from 90 to 99 first hits out of
100. The Spanish REP overlay now places *croquetas* second for *cocretas*. French lists
*gones* second after *gens* for *goens*. The test also checks regressions
found during tuning, including *la crèe glacée* and *tu preses sur*.

Local first-hit counts on additional examples follow. The contextual
samples used one deletion, adjacent swap or substitution in an accepted
word from a Tatoeba sentence. The isolated examples combine the dictionary
catalog with synthetic errors from frequency tables and dictionary entries.

| Sample | Spanish | French |
| --- | ---: | ---: |
| Context used during development, 6,000 per locale | 5,256 → 5,257 | 5,257 → 5,262 |
| Isolated words, 1,923 Spanish and 1,931 French | 1,730 → 1,730 | 1,738 → 1,739 |
| Fresh context, 1,000 per locale | 875 → 875 | 859 → 860 |

The final sample excluded earlier targets and typos within each language.
It shares the source corpus with the frequency tables. One additional
first hit across 2,000 examples gives little evidence of a general gain.
