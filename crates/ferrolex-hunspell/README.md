# ferrolex-hunspell

Spell checking with Hunspell dictionaries in Rust. This crate is part of
[ferrolex](https://github.com/sebastian-software/ferrolex).

It loads an affix file (`.aff`) and a dictionary file (`.dic`), checks words, suggests
corrections, and explains its decisions. The engine is a port of the Hunspell
implementation in [Apache Lucene](https://lucene.apache.org/) 10.6.1.
It extends the suggestion search by default. Use
`dictionary.with_extended_suggestions(false)` for Lucene's suggestion order.

```rust
let dictionary = ferrolex_hunspell::import(
    b"SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\nSFX S Y 1\nSFX S 0 s .\n",
    b"1\nword/S\n",
)?;
assert!(dictionary.contains("words"));
assert_eq!(dictionary.suggest("wrods").words, ["words"]);
# Ok::<(), ferrolex_hunspell::ImportError>(())
```

See the [API documentation](https://docs.rs/ferrolex-hunspell),
[what is supported](https://github.com/sebastian-software/ferrolex/blob/main/docs/hunspell-format.md),
and [how it compares with Hunspell](https://github.com/sebastian-software/ferrolex/blob/main/docs/compatibility.md).

Licensed under the Apache License 2.0. The `NOTICE` file contains the credits.

<!-- ferramenta-family:start -->
**ferrolex** is part of [Ferramenta](https://ferramenta.dev), a family of Rust tools.

Engines: [ferroni](https://ferroni.dev) — Oniguruma-compatible regex engine · [ferriki](https://ferriki.dev) — Shiki-compatible syntax highlighting · [ferromark](https://ferromark.dev) — CommonMark and GitHub Flavored Markdown to HTML · [ferrocat](https://ferrocat.dev) — Translation catalog engine · [ferralk](https://ferralk.dev) — Glob matching and parallel filesystem walking · [ferrugo](https://sebastian-software.github.io/ferrugo/) — PDF previews for untrusted files · [ferrolink](https://ferrolink.dev) — Links, anchors and assets checked against the finished build · [ferrigura](https://ferrigura.dev) — Mermaid diagrams to SVG without a browser · [ferrisma](https://ferrisma.dev) — Image decoding, cropping, resizing and encoding in Rust.

Applications: [palamedes](https://palamedes.dev) — Internationalization for TypeScript applications · [dalo](https://dalo.sh) — Your team's agent setup, versioned like code · [ardo](https://ardo-docs.dev) — Documentation sites built with React.
<!-- ferramenta-family:end -->

<!-- sebastian-software-branding:start -->

<p align="center">
  <a href="https://oss.sebastian-software.com"><img src="https://raw.githubusercontent.com/sebastian-software/oss.sebastian-software.com/main/app/assets/logo-software.svg" alt="Sebastian Software" width="160" /></a><br />
  TypeScript, React &amp; Rust consulting<br />
  Experts in Agentic Software Development<br />
  <a href="https://sebastian-software.de">Work with us</a> · <a href="https://oss.sebastian-software.com">More open source</a>
</p>

<p align="center">Copyright &copy; 2026 Sebastian Software GmbH</p>

<!-- sebastian-software-branding:end -->
