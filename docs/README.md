# Documentation

The [README](../README.md) in the repository root is the best starting point for
installation, the command line, and the Rust API.

## Using ferrolex

- [Command-line workflow](command-line-workflow.md): exit statuses and output
  formats.
- [Node.js package](bindings.md): API, supported platforms, and releases.
- [Dictionary fetching](dictionary-fetching.md): the reviewed catalog with downloads and
  licenses, and the local cache.
- [Online services](online-services.md): downloads, update notices, and usage reports, which
  are off until you turn them on.
- [Privacy](privacy.md): which data the tool, its downloads, and the website process.
- [Source-code analysis](source-code-analysis.md): how `ferrolex analyze` finds words
  in source files.

## The Hunspell engine

- [Rebuild the ranking comparison and test reserve](ranking-workflow.md)
- [Historical ranking studies](ranking-history.md)

- [Hunspell dictionaries](hunspell-format.md): how the files are read and which
  directives have an effect.
- [Suggestions](suggestions.md): order, time limit, several sources, and quality.
- [Explanations](explanations.md): why a word is accepted or rejected.
- [Compatibility](compatibility.md): how the results compare with Apache Lucene and
  with Hunspell.

## Word lists

- [Compiled word lists](binary-format.md): the binary format and frequency lists.

## Maintaining ferrolex

- [Compatibility testing](compatibility-testing.md),
  [robustness testing](robustness-testing.md), and [performance](performance.md):
  how results, safety, and speed are checked.
- [Shared family tooling](family-tooling.md): the tokenizer for related projects.
- [README and brand standard](readme-standard.md) and
  [README themes](readme-theme.md): how the READMEs are generated.
- [Architecture decisions](adr/README.md)
