# `@ferrolex/node`

Native Node.js bindings for the ferrolex spell-checking engine.

```js
const { SpellChecker } = require('@ferrolex/node')

const checker = new SpellChecker('ferrolex\nFerris')
checker.check('ferrolex')
checker.suggest('ferolex')
```

The package also supports strict caller-owned Hunspell files with
`SpellChecker.fromHunspell(affPath, dicPath)` and digest-pinned managed
dictionaries with `await SpellChecker.install(locale, cacheRoot)`. It can also
load a validated standalone runtime artifact with
`SpellChecker.fromRuntimeArtifact(path)` or
`SpellChecker.fromRuntimeArtifactBytes(buffer)`. Dictionary data is never
bundled; callers always select its source files or cache directory.

Supported prebuilt targets cover Linux x64/arm64 glibc and musl, macOS arm64
and x64, and Windows x64 and arm64. The release workflow builds the musl
variants without runtime execution on a glibc runner.
Node.js 22.13 or newer is required.

See the [complete binding documentation][bindings] in the source repository.

[bindings]: https://github.com/sebastian-software/ferrolex/blob/main/docs/bindings.md

<!-- ferramenta-family:start -->
**ferrolex** is part of [Ferramenta](https://ferramenta.dev), a family of Rust tools.

Engines: [ferroni](https://ferroni.dev) — Oniguruma-compatible regex engine · [ferriki](https://ferriki.dev) — Shiki-compatible syntax highlighting · [ferromark](https://ferromark.dev) — CommonMark and GitHub Flavored Markdown to HTML · [ferrocat](https://ferrocat.dev) — Translation catalog engine · [ferralk](https://ferralk.dev) — Glob matching and parallel filesystem walking · [ferrugo](https://sebastian-software.github.io/ferrugo/) — PDF previews for untrusted files · [ferrolink](https://ferrolink.dev) — Links, anchors and assets checked against the finished build · [ferrigura](https://ferrigura.dev) — Mermaid diagrams to SVG without a browser · [ferrisma](https://ferrisma.dev) — Image decoding, cropping, resizing and encoding in Rust.

Applications: [palamedes](https://palamedes.dev) — Internationalization for TypeScript applications · [dalo](https://dalo.sh) — Your team's agent setup, versioned like code · [ardo](https://ardo-docs.dev) — Documentation sites built with React.
<!-- ferramenta-family:end -->
