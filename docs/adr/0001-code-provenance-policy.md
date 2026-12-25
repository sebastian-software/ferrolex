# ADR-0001: Code provenance policy

- Status: accepted
- Date: 2026-08-10
- Last updated: 2026-12-25
- Deciders: Sebastian Werner

## Context

ferrolex is used in commercial products. Their owners need to know where the code comes
from and which license applies. Most spell checkers for Hunspell dictionaries have a
copyleft license: Hunspell (GPL/LGPL/MPL), Nuspell (LGPL), and Spellbook (MPL-2.0, a Rust
rewrite of Nuspell). Apache Lucene contains an implementation under the Apache License
2.0.

Until version 0.4.0, ferrolex had an independently written Hunspell engine.
[ADR-0012](0012-port-lucene-hunspell-engine.md) replaces it with a port of the one in
Lucene.

## Decision

- ferrolex is licensed under the Apache License 2.0 only.
- Code can be ported from projects whose license is compatible with that. Every ported
  file names its source and revision, keeps the license header of the original, and says
  that it was changed. `NOTICE` credits the project.
- Code from other implementations must not be copied, translated, or converted. Reading
  it to understand behavior is allowed.
- **Spellbook must not be used as porting material.** It is written in Rust as well, so
  copying from it would be easy and hard to defend.
- Code written with AI assistance is treated like a contribution of unknown origin. It is
  reviewed for similarity to known implementations, except for the source it is
  intentionally ported from.

The Hunspell engine is a port of Apache Lucene 10.6.1. Lucene itself follows Hunspell in
parts of the suggestion logic, and some of its comments repeat those of Hunspell. ferrolex
says so in `NOTICE` and relies on the license under which the Apache Software Foundation
publishes the code.

## Considered options

- **Independent implementation of everything.** Was the policy until 0.4.0. It allowed the
  MIT license as an option, but reaching the quality of established engines would have
  taken much longer.
- **Strict clean room**, in which nobody who writes code may read other
  implementations. Not required by law, cannot be enforced, and does not work with AI
  assistance.
- **No policy.** Leaves the question of origin to every user.

## Consequences

- `CONTRIBUTING.md` contains the rules, and the pull-request template asks for them.
- Projects that are licensed under GPL-2.0-only cannot use ferrolex, because that license
  is not compatible with the Apache License 2.0.
- Texts about ferrolex must not call the Hunspell engine an independent implementation.

## Validation and review triggers

- Reopen if the origin of code is challenged, or if the Apache Software Foundation changes
  the license or the notices of the ported code.

## References

- [NOTICE](../../NOTICE)
- [Apache Lucene](https://github.com/apache/lucene)
- [Spellbook](https://github.com/helix-editor/spellbook)
