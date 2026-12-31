# Compatibility

The Hunspell engine of ferrolex is a port of the one in Apache Lucene 10.6.1. For the
same dictionary and word, ferrolex checks spelling like Lucene. Suggestions use
[extended ranking](suggestions.md#quality) by default. The parity test disables it
and checks every suggestion in order. The
[last section](#differences-from-lucene) lists the few exceptions.

Lucene in turn implements the format of Hunspell but is not identical to it. The rest
of this page shows what that means in practice.

## Dictionaries of the catalog

For v0.4.0 see the [39-locale comparison against intended corrections](catalog-quality.md).
The historical measurements below predate that release.

The following table compares ferrolex in Lucene mode with Hunspell for the dictionaries of the
[catalog](dictionary-fetching.md). The words come from the dictionaries: entries and
their inflected forms, in several capitalizations, joined words, and generated
misspellings.

| Dictionary | Words | Different | Only ferrolex accepts | Only Hunspell accepts | Same first suggestion |
| --- | ---: | ---: | ---: | ---: | ---: |
| `ar` | 10,185 | 0.00% | 0 | 0 | 73% |
| `bg_BG` | 11,988 | 0.00% | 0 | 0 | 95% |
| `bn_BD` | 9,815 | 0.02% | 0 | 2 | 92% |
| `cs_CZ` | 13,221 | 0.02% | 3 | 0 | 90% |
| `da_DK` | 10,237 | 0.14% | 12 | 2 | 59% |
| `de_AT` | 11,323 | 0.01% | 0 | 1 | 87% |
| `de_CH` | 11,202 | 0.00% | 0 | 0 | 95% |
| `de_DE` | 11,225 | 0.02% | 2 | 0 | 90% |
| `el_GR` | 9,571 | 0.00% | 0 | 0 | 99% |
| `en_GB` | 11,082 | 0.01% | 0 | 1 | 95% |
| `en_US` | 10,743 | 0.03% | 3 | 0 | 92% |
| `es_ES` | 11,324 | 0.02% | 0 | 2 | 87% |
| `fa_IR` | 7,085 | 0.00% | 0 | 0 | 86% |
| `fr_FR` | 13,142 | 0.72% | 0 | 95 | 88% |
| `hi_IN` | 9,393 | 0.00% | 0 | 0 | 95% |
| `hr_HR` | 13,270 | 0.00% | 0 | 0 | 86% |
| `hu_HU` | 9,879 | 2.55% | 214 | 38 | 74% |
| `id_ID` | 10,195 | 0.04% | 3 | 1 | 88% |
| `it_IT` | 11,706 | 0.05% | 0 | 6 | 91% |
| `ko_KR` | 6,667 | 0.00% | 0 | 0 | 91% |
| `lb_LU` | 11,260 | 0.05% | 0 | 6 | 91% |
| `lt_LT` | 13,305 | 0.00% | 0 | 0 | 92% |
| `lv_LV` | 13,231 | 0.00% | 0 | 0 | 91% |
| `nb_NO` | 9,543 | 0.03% | 3 | 0 | 90% |
| `nl_NL` | 10,215 | 0.38% | 36 | 3 | 86% |
| `nn_NO` | 9,564 | 0.00% | 0 | 0 | 94% |
| `pl_PL` | 12,323 | 0.00% | 0 | 0 | 91% |
| `pt_BR` | 10,896 | 0.12% | 0 | 13 | 95% |
| `pt_PT` | 11,309 | 0.00% | 0 | 0 | 93% |
| `ro_RO` | 11,910 | 0.01% | 0 | 1 | 92% |
| `ru_RU` | 12,840 | 0.00% | 0 | 0 | 94% |
| `sk_SK` | 11,734 | 0.00% | 0 | 0 | 93% |
| `sl_SI` | 11,685 | 0.03% | 4 | 0 | 89% |
| `sv_SE` | 9,570 | 0.00% | 0 | 0 | 94% |
| `tr_TR` | 12,546 | 0.00% | 0 | 0 | 92% |
| `uk_UA` | 12,684 | 0.00% | 0 | 0 | 95% |
| `vi_VN` | 9,452 | 0.00% | 0 | 0 | 84% |

*Different* is the share of words that only one of the two accepts. *Same first
suggestion* refers to 300 misspelled words for each language, except for those on which
Lucene spends more than five seconds. For Bulgarian, Lucene completed 259 of 300
searches. For Danish, Lucene completed 96 of the
300 searches. All 96 suggestion lists matched ferrolex in full, including the order.
The 59% in the table compares the first suggestion with Hunspell. For a test
against intended corrections, see [suggestion quality](suggestions.md#quality).

We measured the 18 ferrolex-words v0.2.0 dictionaries and the Bulgarian, Croatian,
Latvian, Lithuanian and Slovenian dictionaries on 2026-12-29, Danish on
2026-12-28, and the rest on 2026-12-25. We used Hunspell at commit
[`5c3bd546`](https://github.com/hunspell/hunspell/commit/5c3bd54650936e0546b843f0d99be7fe8033a3a8)
and the script `reference/hunspell/compare.sh`. The numbers describe this sample. Words
in real texts are distributed differently.

### Known problems

- **Hungarian** has the most differences. Its dictionary uses flags that Lucene merges
  when it reads the file, so that ferrolex accepts some wrong compounds. In another
  sample with more compounds, 13% of the words differed.
- **French**: ferrolex rejects some names after a shortened article, for example
  `d'Osh`.
- **Dutch**: ferrolex accepts some compounds that Hunspell rejects, for example
  `werkwoordvervoeging`.
- **Bengali**: the affix file is slightly malformed and has to be loaded with
  [tolerance](hunspell-format.md#slightly-malformed-files). `ferrolex dictionary
  install` does that by itself.
- **Greek** words in capitals are usually written without their accents, for example
  `ΑΡΘΡΟ` for `άρθρο`. Both ferrolex and Hunspell reject them.
- **Vietnamese** texts have a space after every syllable. The dictionary lists syllables,
  so it finds wrong ones but not wrong combinations of correct ones.
- **Suggestions** can differ in order and number, as the last column shows. In languages
  with rich inflection, both engines often find different good corrections.

## Hunspell's test suite

Hunspell has 184 test dictionaries with correct and wrong words. ferrolex passes 169 of
them completely, and in Lucene mode passes 33 of the 38 that also have expected suggestions. The tests name
the others in `DIFFERENT_WORDS` and `DIFFERENT_SUGGESTIONS` in
[`hunspell_suite.rs`](../crates/ferrolex-hunspell/src/lucene_tests/hunspell_suite.rs).
They concern rare cases, for example some patterns at compound boundaries, and features
that Lucene does not have, such as phonetic rules (`PHONE`).

## Languages without dictionaries

Chinese and Japanese are written without spaces between words. Hunspell dictionaries do
not solve how to find the words in a text, so the catalog does not include these
languages.

## Differences from Lucene

- By default the search continues after a successful `REP` replacement.
  Use `dictionary.with_extended_suggestions(false)` in Rust for Lucene's behavior.
- Extended suggestions usually put candidates accepted only as compounds last. A word with
  its own entry or a valid affix derivation counts as standalone. For title-case
  input, lowercase candidates share the lower priority of compound-only words.
  [Nearby compounds](suggestions.md#hunspell-dictionaries) can outrank distant alternatives.

- Within each group, extended suggestions favor adjacent swaps and doubled-letter
  errors alongside `REP` and `MAP` matches in the original case.
- Words are UTF-8 at the interface, and the engine counts Unicode characters where Lucene
  counts UTF-16 units. This only matters for characters beyond U+FFFF, such as emoji.
- Suggestions stop after 250 ms by default and then return what was found. In Lucene,
  this is one of several modes, and longer searches can fail instead.
- Empty entries in `BREAK` and `MAP` tables are skipped. In Lucene, they lead to an endless
  loop or an exception.
- Word breaks are limited to 256 levels, where Lucene can exceed the stack.
- `ICONV` and `OCONV` can make a word at most 256 characters longer. Beyond that, a word is
  not in the dictionary, a suggestion or a stem stays as it was before `OCONV`, and a
  dictionary with such an entry or affix cannot be loaded. In Lucene, some tables fill the
  memory or the stack.
- The same limit of 256 additional characters applies to the replacements in `REP`, `MAP`,
  and `CHECKCOMPOUNDPATTERN`, and to those from `ph:` fields. Longer ones are ignored.
- The text of an affix and the text that it replaces can have at most 256 characters each.
  Otherwise, the dictionary cannot be loaded. The longest affix in the catalog has 29.
- Every `ph:` field adds replacement rules with a copy of its word, also if entries share
  the fields with an `AM` alias. A dictionary cannot be loaded if these rules need more
  than about 40 megabytes. Those of the Hungarian dictionary need half a megabyte.
- For suggestions, a word is split at its dashes at most three times in a row. This only
  matters if `ICONV` adds dashes to the parts, for which Lucene can exceed the stack.
- Compounds have at most 258 parts, where Lucene can exceed the stack.
- The part of an affix condition that covers the removed text can use the common syntax of
  regular expressions, including groups and look-arounds. Lucene passes it to Java, which
  also knows flags like `(?i)`, classes like `\p{L}`, and back references. ferrolex ignores
  rules with these. Hunspell does not have them, and no dictionary in the catalog uses them.
- If an affix condition has brackets or other special characters, the text that the rule
  removes can have at most 127 characters. With groups, repetitions, or alternatives, the
  condition can also cover at most 127 characters of the remaining word. Otherwise, the
  dictionary cannot be loaded. The same applies if nested repetitions make it too much
  work to compare the condition with the removed text.
- With `COMPLEXPREFIXES`, the search for the roots of a word ends once removing two or more
  prefixes led to 256 different remaining words, even if there are others to try. The same
  word counts again if another prefix was removed last. If prefixes do not make a word
  shorter, Lucene searches until it exceeds the stack.

Errors have the same cause as in Lucene but another text.
