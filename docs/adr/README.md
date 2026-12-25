# Architecture Decision Records

This directory holds the project's durable decisions and their rationale.

## Convention

- **Lifecycle: living records.** Each file always contains the *current*
  decision and is edited in place when the decision evolves. Earlier versions
  live in Git history; there is no supersession chain. This trades a weaker
  in-document audit trail for cheaper reads — one file per decision is always
  authoritative.
- **Naming:** zero-padded number plus kebab-case slug, e.g.
  `0001-code-provenance-policy.md`. Numbers give stable ordering; the file
  identity never changes even as content evolves.
- **Status vocabulary:** `proposed`, `accepted`, `rejected`, `deprecated`.
  (`superseded` is unused — living records are updated, not replaced.)
- **Change tracking:** every record carries a `Last updated` date. Update it
  on every semantic edit.
- **Language:** US English (see ADR-0003).

ADRs hold rationale and direction. Exact values and enforcement live in code,
configuration, CI, and the [GitHub delivery epics](https://github.com/sebastian-software/ferrolex/issues?q=is%3Aissue%20label%3Aepic).

## Index

| ADR | Title | Status |
| --- | --- | --- |
| [0001](0001-code-provenance-policy.md) | Code provenance policy | accepted |
| [0002](0002-native-only-performance-focus.md) | Native-only, CPU- and memory-optimized engine | accepted |
| [0003](0003-project-language-us-english.md) | Project language is US English | accepted |
| [0004](0004-conventional-commits-and-release-please.md) | Conventional Commits and Release Please | accepted |
| [0005](0005-project-name-ferrolex.md) | Project, crates, and CLI binary are named ferrolex | accepted |
| [0006](0006-compiled-format-safety-and-layout.md) | Compiled format: owned loading, little-endian, byte-identical | accepted |
| [0007](0007-dictionary-distribution.md) | Reviewed dictionaries, own archives, and local caches | accepted |
| [0008](0008-no-cspell-compatibility.md) | Own directive format, no cspell compatibility | accepted |
| [0009](0009-language-aware-source-analysis.md) | Keep document parsing outside ferrolex | accepted |
| [0010](0010-external-integration-support-tiers.md) | Node.js is the only direct runtime integration | accepted |
| [0011](0011-readme-theme-composition.md) | README theme composition | accepted |
| [0012](0012-port-lucene-hunspell-engine.md) | Port the Hunspell engine from Apache Lucene | accepted |
| [0013](0013-optional-online-services.md) | Online services only after consent | accepted |
