# Hunspell dictionaries

A Hunspell dictionary consists of an affix file (`.aff`) and a dictionary file
(`.dic`). The dictionary file lists words. The affix file says how they are
inflected, joined, and corrected.

`ferrolex-hunspell` reads these files and works with them in the same way as Apache
Lucene 10.6.1, from which it is ported. [Compatibility](compatibility.md) describes
how well the results match those of Hunspell itself.

## Loading a dictionary

`import` receives the bytes of both files:

```rust
let affix = b"SET UTF-8\nSFX S Y 1\nSFX S 0 s .\n";
let words = b"1\nword/S\n";
let dictionary = ferrolex_hunspell::import(affix, words)?;
assert!(dictionary.contains("words"));
# Ok::<(), ferrolex_hunspell::ImportError>(())
```

The importer does not access the file system and needs no other files at run time. A
loaded dictionary cannot be changed and can be shared between threads.

### Encoding

`SET` declares the encoding of both files. Without it, they are read as ISO-8859-1.
Supported are UTF-8 and the single-byte encodings that dictionaries use: ISO-8859-1 to
ISO-8859-16, KOI8-R, KOI8-U, windows-1250 to windows-1258, and TIS-620.

Malformed UTF-8 is replaced by U+FFFD, because some published dictionaries contain
it. A byte that is undefined in a single-byte encoding is an error.

### Errors

A malformed file is rejected as a whole. `ImportError` names the file, the line if it
is known, and the problem. There are no warnings and no partial results. Unknown
directives are ignored.

### Slightly malformed files

Some published dictionaries contain wrong counts or duplicate rules. `ImportOptions`
has a switch for each of these problems, and `ImportOptions::tolerant()` turns them all
on:

| Option | Accepts |
| --- | --- |
| `tolerate_affix_rule_count_mismatches` | `PFX` and `SFX` blocks with fewer or more rules than declared |
| `tolerate_rep_rule_count_mismatches` | `REP` tables with a wrong count |
| `tolerate_duplicate_conversion_mappings` | repeated `ICONV` and `OCONV` mappings; the last one counts |

The switches are off by default. On the command line, use `--tolerant`. Of the
[catalog](dictionary-fetching.md), only the Bengali dictionary needs them.

## Dictionary file

The first line is the approximate number of entries and is skipped. Every other line is
an entry:

```text
word[/flags] [morphological data]
```

Lines that begin with `#` or a tab are comments. `\/` stands for a slash in a word.
Flags refer to rules in the affix file. Morphological data has the form `xx:value`. Only
the `ph:` field has an effect: it names a common misspelling or pronunciation that
improves suggestions.

## Affix file

### General

| Directive | Meaning |
| --- | --- |
| `SET` | Encoding of both files |
| `FLAG` | Notation of flags: a single character (default), `UTF-8`, `long`, or `num` |
| `LANG` | Language. Turkish and Azerbaijani use their own rules for dotted and dotless i |
| `AF`, `AM` | Numbered shortcuts for sets of flags and for morphological data |
| `ICONV`, `OCONV` | Replacements before a word is checked and before a suggestion is returned |
| `IGNORE` | Characters that are removed from words before they are compared |
| `BREAK` | Where a word can be split into parts that are checked on their own. By default at hyphens |
| `WORDCHARS` | Characters that belong to words. Available as `word_characters()` |

### Affixes

| Directive | Meaning |
| --- | --- |
| `PFX`, `SFX` | Rules for prefixes and suffixes |
| `COMPLEXPREFIXES` | Allows two prefixes and one suffix instead of one prefix and two suffixes |
| `FULLSTRIP` | An affix can replace the whole word |
| `CIRCUMFIX` | Prefix and suffix that only occur together |
| `NEEDAFFIX`, `PSEUDOROOT` | The entry is not a word without an affix |

### Restrictions on words

| Directive | Meaning |
| --- | --- |
| `FORBIDDENWORD` | The word is wrong, even if rules would allow it |
| `KEEPCASE` | Other capitalizations are not accepted |
| `CHECKSHARPS` | `SS` can stand for `ß` in words in capitals |
| `NOSUGGEST`, `SUBSTANDARD` | The word is correct but never suggested |

### Compounds

| Directive | Meaning |
| --- | --- |
| `COMPOUNDFLAG` | Words that can be part of a compound |
| `COMPOUNDBEGIN`, `COMPOUNDMIDDLE`, `COMPOUNDEND` | Words that can be the first, a middle, or the last part |
| `ONLYINCOMPOUND` | Words that only occur in compounds |
| `COMPOUNDMIN`, `COMPOUNDWORDMAX` | Shortest part and highest number of parts |
| `COMPOUNDRULE` | Patterns of flags that describe allowed compounds |
| `COMPOUNDPERMITFLAG`, `COMPOUNDFORBIDFLAG` | Affixes that are allowed inside of compounds, and affixes that prevent them |
| `CHECKCOMPOUNDDUP`, `CHECKCOMPOUNDREP`, `CHECKCOMPOUNDCASE`, `CHECKCOMPOUNDTRIPLE`, `SIMPLIFIEDTRIPLE`, `CHECKCOMPOUNDPATTERN` | Checks at the boundary between two parts |
| `FORCEUCASE` | Compounds with this part begin with a capital letter |

### Suggestions

| Directive | Meaning |
| --- | --- |
| `REP`, `MAP` | Common misspellings and groups of similar characters |
| `KEY`, `TRY` | Neighboring keys and the characters to try |
| `NOSPLITSUGS` | Does not suggest two words for one |
| `MAXNGRAMSUGS`, `MAXDIFF`, `ONLYMAXDIFF` | Number and similarity of the words that are found by comparison with the whole dictionary |

### Without effect

All other directives are ignored. In published dictionaries these are, for example,
`COMPOUNDROOT`, `COMPOUNDSYLLABLE`, `SYLLABLENUM`, `COMPOUNDMORESUFFIXES`,
`MAXCPDSUGS`, `SUGSWITHDOTS`, `WARN`, `FORBIDWARN`, `PHONE`, `HOME`, `NAME`, and
`VERSION`.

## Capitalization

An entry also matches with a capital first letter and in all capitals. An entry that
contains capitals, such as `Paris`, matches as written and in all capitals.
`KEEPCASE` and `FORCEUCASE` restrict this.

Case is mapped character by character, as in Java. `ImportOptions::ignore_case` turns
the comparison of case off altogether.

## Untrusted files

Loading never executes anything and never allocates memory for a declared count, only
for data that is there. Memory and time are therefore proportional to the size of the
files. Real dictionaries need a few times their size, but `ICONV` can add up to 256
characters to every entry, and the rules from `ph:` fields can need up to 40 megabytes.
Applications that accept dictionaries from others should limit the size of the files.

Checking a word has no time limit. Hostile dictionaries can make it slow.
