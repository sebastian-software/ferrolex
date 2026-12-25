# ferrolex-cli

The command-line tool of [ferrolex](https://github.com/sebastian-software/ferrolex).

It checks words, plain text, and source files with Hunspell dictionaries and word lists,
suggests corrections, explains results, and downloads reviewed dictionaries. Reports are
available as text and as JSON.

```sh
cargo install ferrolex-cli
ferrolex dictionary install en_US --cache dictionaries
ferrolex check --hunspell dictionaries/en_US/en_US.aff --file README.md
```

The first download asks whether you want
[online services](https://github.com/sebastian-software/ferrolex/blob/main/docs/online-services.md).
They are off until you turn them on.

See the [command-line workflow](https://github.com/sebastian-software/ferrolex/blob/main/docs/command-line-workflow.md).

The CLI is a supporting interface. Library consumers should use the public
Rust API from the [`ferrolex`](https://docs.rs/ferrolex) crate directly.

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
