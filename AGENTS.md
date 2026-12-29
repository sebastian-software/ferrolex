# Repository guidance

Read this file together with [CONTRIBUTING.md](CONTRIBUTING.md) before
changing code or durable repository artifacts.

## Language and commits

- All durable repository artifacts use US English
  ([ADR-0003](docs/adr/0003-project-language-us-english.md)).
- Commit messages follow Conventional Commits and Release Please derives
  versions and changelogs from them; CI validates the pull-request title as
  well ([ADR-0004](docs/adr/0004-conventional-commits-and-release-please.md)).

## Contribution boundaries

- `crates/ferrolex-hunspell` is a port of Apache Lucene 10.6.1 and must give the
  same results. Keep its license headers and `NOTICE`, and put intentional
  differences from Lucene into separate, documented changes. See
  [ADR-0012](docs/adr/0012-port-lucene-hunspell-engine.md).
- Do not port code from projects with an incompatible license. Do not use
  Spellbook as porting material; review AI-assisted changes for structural
  closeness to other implementations. See [CONTRIBUTING.md](CONTRIBUTING.md) and
  [ADR-0001](docs/adr/0001-code-provenance-policy.md).
- Treat the public Rust engine, CLI, Hunspell compatibility, suggestions, and
  the Node.js package as the product boundary.

## Validation

- Use `just quick` for the fast local product-crate loop and `just gate` for
  deterministic CI-parity validation. `just coverage` reproduces the CI
  line-coverage gate and needs cargo-llvm-cov; `just fuzz-smoke` is an
  explicit, nightly-only opt-in.
- The supported MSRV is declared in the workspace `Cargo.toml`; the pinned
  `rust-toolchain.toml` and helper scripts read or verify that policy.
- The Ferramenta family block in the README surfaces is generated from the
  registry in [ferramenta](https://github.com/sebastian-software/ferramenta);
  never edit it between its markers. Run `just readme` to re-render it (needs
  Node.js and network access); CI checks it with
  `node scripts/readme-family.mjs --check`. See
  [CONTRIBUTING.md](CONTRIBUTING.md#readme-family-block).
- After changes to the Hunspell engine, compare it with Lucene:
  `just parity en_US de_DE de_AT hu_HU ar` (needs Java 25 and network access). See
  [compatibility-testing.md](docs/compatibility-testing.md).
- Published dictionaries and Hunspell's test suite are downloaded for tests and
  must never be committed.

## Decision records

The authoritative ADR index is [docs/adr/README.md](docs/adr/README.md).
Update the relevant living ADR when a change alters a documented architectural
or product-boundary decision.

---

# Project-owned tooling

- Tooling configuration belongs to this repository; review changes with the
  native checks in CONTRIBUTING.md. Use the shared `project-infra` skill for
  infrastructure guidance.
- Do not hand-edit generated files or the README generator marker sections.

Node repositories:

- Fix or format every file reported by `oxfmt` whenever practical.
- For generated files, prefer formatting in the generator step.
- If formatting is not viable, use repo-local `.prettierignore`.
- Keep generated-file ignores in the workspace's `.prettierignore`.

Rust repositories:

- Keep `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets --all-features -- -D warnings` green.
- Lint levels belong in `[workspace.lints]`, never in `rustfmt.toml`.
- `rust-version` in `Cargo.toml` is the only MSRV; every other mention is a
  derived copy.
- Record a cargo-deny finding as a narrow, commented exception in `deny.toml` —
  never by widening the license allow-list.
