# ADR-0012: Port the Hunspell engine from Apache Lucene

- Status: accepted
- Date: 2026-12-25
- Last updated: 2026-12-29
- Deciders: Sebastian Werner

## Context

The independently written Hunspell engine of ferrolex 0.4.0 passes 124 of the 184 test
sets in Hunspell's own suite. Apache Lucene 10.6.1 ships an Apache-2.0 implementation of
the same format that passes 169, reproduces 33 instead of 5 of the 38 suggestion
lists, and is faster by a wide margin on German.

## Decision

Replace recognition and suggestions for Hunspell dictionaries with a mechanical
one-to-one port of Lucene's `analysis.hunspell` package at release 10.6.1. This
includes its loading and error behavior, so the strict and lenient import modes
and their diagnostics go away.

Recognition and the compatibility mode aim at parity with Lucene, including for languages
where Lucene is weaker than the previous engine. Deviations toward Hunspell follow
as separate changes after parity, so that porting mistakes and deliberate
improvements never mix.

Rust, the CLI, and Node use extended suggestions by default. The search continues after
a successful `REP` replacement to recover candidates that early termination hides.
It usually ranks words accepted only as compounds below standalone words because
productive compounding admits many unlikely corrections. A nearby compound can outrank distant alternatives when no standalone word is a dictionary replacement or one edit away. For title-case input,
lowercase candidates share the lower priority to avoid promoting verb forms
over capitalized nouns such as `Vorschlag`. Within each group,
favor a single swap or doubled-letter edit alongside original-case dictionary
replacements. A general edit distance demoted valid replacements such as
`Strasse` to `Straße`. The extended search put the intended correction first in 121 of 136 cases,
up from 103, with no first-place losses on this sample. Recognition stays unchanged.
CI selects `with_extended_suggestions(false)` to check parity with Lucene and
measures both modes on the same [misspellings](../suggestions.md#quality).

For supported bundles, a separate ranking module adds dictionary-validated
candidates and applies the bundled language model after the Lucene search.
This is the default in the CLI and Node when both tables are present.
Rust byte imports need the tables or a bundle path from the caller.
Disabling extended suggestions skips both stages. Recognition, explanations
and stems do not use the tables.

Words enter and leave the engine as UTF-8, while Lucene uses UTF-16. Inside, the
engine counts Unicode scalar values, because Lucene's algorithms jump between
character positions. Both give the same result for all characters Lucene
supports. Flags stay 16-bit values, as in Lucene.

The repository restarts from an empty history. The previous one stays available
as `legacy/2026-12` and through the release tags. The C, Python, LSP, and VS Code
prototypes are not carried over.

ferrolex moves from `MIT OR Apache-2.0` to Apache-2.0 as a whole, with a
`NOTICE` file that credits Lucene and states that parts of its suggestion logic
follow Hunspell and MySpell.

Word lists and user dictionaries keep the existing suggestion engine. The
Hunspell runtime cache, its artifacts, and `DictionaryIr` are removed.

## Considered options

- **Keep improving the independent engine.** Preserves the MIT option and the
  independence claim, but 60 failing test sets remain and the suggestion engine
  would need a redesign.
- **Port only recognition.** Avoids the passages that follow Hunspell, but gives
  up better suggestions, which are a main reason for the change.
- **License only the ported crates under Apache-2.0.** Keeps MIT for the rest,
  but is hard to explain for crates that share one version and one release.

## Consequences

- [ADR-0001](0001-code-provenance-policy.md) allows porting from Apache Lucene and drops
  the claim of an independent implementation.
- Results are compared with Lucene in CI; see
  [Compatibility testing](../compatibility-testing.md).
- Projects limited to GPL-2.0-only cannot use new ferrolex releases.
- The API breaks. The change ships as version 0.5.0.
- Hungarian gets worse until a later deviation fixes it: in a generated sample,
  disagreement with Hunspell rises from 3.85% to 13.33%. Lucene merges distinct
  affix flags while decoding the file.
