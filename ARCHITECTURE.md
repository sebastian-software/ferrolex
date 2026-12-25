# Architecture

ferrolex is a spell-checking engine, not a document-analysis framework. Its
core boundary starts with dictionary bytes and ends with deterministic word
recognition and suggestions.

```text
  Hunspell dictionaries (.aff, .dic)            word lists
     your own, or from the catalog        plain, compiled, user words
      (ferrolex-dictionaries)          (ferrolex-core, ferrolex-compiler)
                │                                   │
                ▼                                   │
        ferrolex-hunspell                           │
   recognition and suggestions                      │
                │                                   │
                └─────────────────┬─────────────────┘
                                  ▼
                    ferrolex-core: Dictionary, Checker
                                  │
                                  ▼
                    ferrolex-suggest: suggestions
                       from all sources together
                                  │
              ┌───────────────────┼───────────────────┐
              ▼                   ▼                   ▼
       ferrolex (Rust)     ferrolex-node         ferrolex-cli
```

## Product crates

- `ferrolex-core` contains the `Dictionary` trait, word lists, user dictionaries,
  normalization, and `Checker`, which combines several dictionaries.
- `ferrolex-hunspell` loads Hunspell dictionaries, checks words, and suggests
  corrections. It is a port of the implementation in Apache Lucene
  ([ADR-0012](docs/adr/0012-port-lucene-hunspell-engine.md)).
- `ferrolex-suggest` finds similar words in word lists and merges them with the
  suggestions of Hunspell dictionaries.
- `ferrolex-dictionaries` contains the reviewed catalog. It verifies dictionaries and
  installs them into a directory that the caller chooses. It contains no dictionaries and
  downloads none.
- `ferrolex-node` makes the engine available in Node.js. It should expose the same
  concepts rather than grow a separate spell checker.

The root `ferrolex` crate is the public Rust package. It re-exports these crates as
`ferrolex::hunspell`, `ferrolex::suggest`, and `ferrolex::dictionaries`, with common types
also at the crate root.

## Supporting crates

- `ferrolex-cli` is the command-line interface.
- `ferrolex-compiler` writes and reads [compiled word lists](docs/binary-format.md).
- `ferrolex-text` splits text into words, and `ferrolex-code` finds words in source code.
  They do not know Markdown, PO, TypeScript, or other formats and must not acquire
  parser dependencies.

## Inside the Hunspell engine

The modules of `ferrolex-hunspell` have the names of the Java classes that they were
ported from, so that both can be compared:

| Task | Modules |
| --- | --- |
| Reading files | `loading`, `decoding`, `flags`, `affix_condition`, `pattern` |
| Data of a dictionary | `dictionary`, `word_storage`, `affix_trie`, `flag_enumerator`, `conv_table` |
| Checking words | `hunspell`, `stemmer`, `compound_rule`, `check_compound_pattern`, `word_case` |
| Suggestions | `suggester`, `modifying_suggester`, `generating_suggester`, `trigram_scorer`, `suggestible_entry_cache` |

`char_data` and `charset_data` contain generated tables with the character properties and
encodings of Java. `lucene_tests` contains the tests of Lucene, and `parity` the comparison
with it ([Compatibility testing](docs/compatibility-testing.md)).

## Consumer-owned format integration

Document-aware projects own parsing and selection of human-language content.
Designed-for consumers such as [ferromark](https://github.com/sebastian-software/ferromark)
can pass Markdown prose, [ferrocat](https://github.com/sebastian-software/ferrocat)
can pass translatable PO strings, and [OXC](https://oxc.rs) can pass selected
TypeScript comments, strings, or identifiers to the same ferrolex dictionary
and suggestion APIs. These are intended integration boundaries, not shipped
ferrolex-owned adapters. ferrolex does not embed their parsers or duplicate
their syntax policies.

## Normalization boundary

`Normalization::Exact` preserves the supplied UTF-8 form. `Nfc` and `Nfkc`
transform both the entries of word lists and lookup queries before comparison. None of
these options changes case.
