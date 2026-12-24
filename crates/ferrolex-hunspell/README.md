# ferrolex-hunspell

Hunspell-compatible dictionary import for [ferrolex](https://github.com/sebastian-software/ferrolex).

The importer accepts the documented supported subset of textual Hunspell AFF
and DIC files, reports source-aware diagnostics, and produces a dictionary with
recognition and suggestion metadata.

```rust
use ferrolex_core::Dictionary;
use ferrolex_hunspell::{import, ImportMode};

let imported = import(
    "example.aff",
    "SET UTF-8\n",
    "example.dic",
    "1\nferrolex\n",
    ImportMode::Strict,
)?;
assert!(imported.dictionary().contains("ferrolex"));
# Ok::<(), ferrolex_hunspell::ImportError>(())
```

See the [API documentation](https://docs.rs/ferrolex-hunspell), the
[Hunspell format guide](https://github.com/sebastian-software/ferrolex/blob/main/docs/hunspell-format.md),
and the [compatibility notes](https://github.com/sebastian-software/ferrolex/blob/main/docs/locale-compatibility.md).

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
