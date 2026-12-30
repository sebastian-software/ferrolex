# Contributing to ferrolex

## Language and commits

All durable repository artifacts use US English. Commit messages follow the
[Conventional Commits](https://www.conventionalcommits.org/) specification;
pull-request titles are checked in CI. Release Please creates one product
release PR for the whole Rust workspace. All public workspace crates share a
version and release record through the root `ferrolex` umbrella package. The
`Release version contract` CI gate verifies member versions, internal Cargo
requirements, the release manifest, and the root-only Release Please configuration on every change. The Rust
strategy updates every member manifest and Cargo.lock; explicit TOML extra-files
update inherited internal requirements in `[workspace.dependencies]`. Do not add
the independent-package `cargo-workspace` plugin: it generates per-crate release
records and candidates instead of one coordinated product release.

## Releasing

Merging the Release Please PR creates the GitHub release and automatically
dispatches the release workflow on the exact `ferrolex-v*` tag. The workflow
verifies that the dispatch input matches its ref, the commit is reachable
from `main`, and the GitHub release is published. The Rust workspace and
npm package versions must match the tag. The workflow then compares all
dictionaries of the catalog with Lucene. After that, it
publishes the public workspace crates to crates.io in dependency order. The
registry jobs run automatically in the tag-restricted `npm-release`
environment.
The publish step exchanges the workflow's OIDC identity for a short-lived
crates.io Trusted Publishing token. Configure the repository and exact release
workflow as a trusted publisher for each of the nine public ferrolex crates;
no long-lived `CARGO_REGISTRY_TOKEN` secret is required.

Publishing is resumable: the script skips an exact crate version already on
crates.io and waits for every upload to reach Cargo's index before continuing.
If the crate publish job fails, rerun it on the same tag. To retry dispatch,
select that tag as the workflow ref and enter it in the `tag` input.
The release workflow builds the seven declared Node.js platform packages,
publishes them with npm Trusted Publishing, and publishes `@ferrolex/node`
last. This job can be rerun as well, because it skips versions that npm already has.
After 14 days, the built packages are gone and the whole workflow has to run again.
CI packs the same packages for every change with
`scripts/publish-node-packages.sh --dry-run`.

npm needs a trusted publisher for the root package and for every `@ferrolex/node-*`
package. Check these settings of all eight packages on npmjs.com before a release:

- The workflow is `release-please.yml`, and the environment is `npm-release`.
- Direct publishing with `npm publish` is allowed. New trusted publishers only allow
  staged publishing unless this is selected, and then the job fails.

## Developing

### Rust toolchain and MSRV

`workspace.package.rust-version` in the root `Cargo.toml` is the single source
of truth for the MSRV. The version is raised only when a change needs a newer
compiler, and it is never more than four stable releases behind the current
stable Rust. Two surfaces cannot read the manifest at use time: the pinned
`rust-toolchain.toml` that rustup consumes and the README badge. Raise the MSRV
in `Cargo.toml`, then run
`cargo xtask msrv --sync`; the matching `--check` runs
in `just gate` and in CI and fails on drift.

The pinned `rust-toolchain.toml` selects the supported toolchain locally. CI also
runs the checks with the newest stable Rust, whose Clippy can find more. Run the
same core checks as CI:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

These commands mirror the Rust gate in the [CI workflow](.github/workflows/ci.yml):

- The `[workspace.lints]` tables in [Cargo.toml](Cargo.toml) select the lints of
  the compiler and of Clippy for all crates, and `-D warnings` promotes every
  warning to a failure. An exception needs an `#[expect]` with a reason.
- `RUSTDOCFLAGS="-D warnings"` applies the same fail-on-warning policy to
  rustdoc, for example to broken links.
- `scripts/check-public-api.sh` compares the public API of a pull request with
  its base. An incompatible change needs a commit that announces it with `!`,
  because Release Please derives the next version from the commits. The title of
  the pull request needs the `!` as well. The script finds most incompatible
  changes, but not all, for example none in the type of a return value.
- Pull-request titles must use the Conventional Commits format; the
  [title workflow](.github/workflows/conventional-commits.yml) checks the
  title independently of the commit messages.

The repository also provides a tiered local runner when
[just](https://github.com/casey/just) is installed:

```sh
just quick
just gate
```

`quick` is the short feedback loop for formatting, the workspace clippy
configuration promoted to errors, and focused product-crate tests. `gate`
adds the workspace documentation and tests, benchmark compilation, cargo-deny,
release-contract checks, and package validation. It intentionally does not download
dictionaries, install tools, or require publishing credentials; those network- and
credential-dependent workflows remain explicit. Only Cargo downloads the dependencies in
`Cargo.lock` that it does not have yet, before it builds the workspace. The package
validation then builds every crate offline from the files in its package.

External and internal dependency versions are declared once in the root
`[workspace.dependencies]` table. Member manifests inherit those entries so a
dependency upgrade updates one policy location and keeps the workspace graph
aligned.

### Changes to the Hunspell engine

Recognition and the Lucene suggestion mode in `crates/ferrolex-hunspell` must
match Apache Lucene 10.6.1. The default ranking has a separate quality test. Compare them after every change to it:

```sh
just parity en_US de_DE de_AT hu_HU ar
```

This needs Java 25 and network access; see
[Compatibility testing](docs/compatibility-testing.md). Without `just`, run
`scripts/check-hunspell-compatibility.sh target/compatibility en_US de_DE de_AT hu_HU ar`.

An intentional difference from Lucene needs a separate change that explains it and
updates [Compatibility](docs/compatibility.md).

### Dictionary archives

The [catalog](docs/dictionary-fetching.md#catalog) links to one ZIP archive per
dictionary. For ferrolex-words, pin the release tag in `WORDS_RELEASE`. Compare each
ZIP with the size and SHA-256 in the release manifest. Check its notices, license
expression and included source archives. Record the ZIP size and digest and the
digests of both extracted files in `catalog.rs`. The archive workflow mirrors the
original bytes.

To verify all release archives against the catalog, run

```sh
cargo run --release -p ferrolex-dictionaries --example dictionary_archives -- build target/archives
cargo test --test dictionary_docs
FERROLEX_ARCHIVES="$PWD/target/archives" cargo test --release -p ferrolex-cli --bin ferrolex installs_catalog_archives -- --ignored
```

The documentation test prints the rows that have to change in `docs/dictionary-fetching.md`.

If a dictionary with the GPL or LGPL as its only choice was generated from other files
and the ZIP does not contain them, add
an archive with these files to `crates/ferrolex-dictionaries/src/sources.rs`. Its version
has to be the one from which the dictionary was generated.

Pull requests build all archives that are not on the server yet and compare them with the
checksums. After the merge, the
[workflow](.github/workflows/dictionary-archives.yml) uploads them to Bunny Storage. It
never replaces or deletes a file, because released versions of ferrolex refer to them. The
upload needs the repository variables `BUNNY_STORAGE_HOSTNAME` and `BUNNY_STORAGE_ZONE` and
the secret `BUNNY_STORAGE_ACCESS_KEY`.

An archive is not built again once it is on the server. That way, an update of the
compression library, which can change the bytes, does not matter.

### Coverage gate

The `Rust coverage` job in the [CI workflow](.github/workflows/ci.yml) runs
`scripts/check-coverage.sh`. The script fails when the tests cover too few lines, and is
the only place that sets the minimum; the README badge repeats it. Test files that only
run in the comparison with Lucene do not count, because they would hide how well the code
of the products is covered. No external coverage service is involved. Every run appends
the result to the workflow run summary.

Run the same check locally with
[cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) 0.9 or newer installed and the
`llvm-tools` component added:

```sh
just coverage
```

It stays out of `just gate` because it needs a tool the gate does not otherwise install.

### Project-owned Node workspace configuration

ferrolex has no root `package.json`. Its Node projects are
`crates/ferrolex-node` (the published `@ferrolex/node` binding) and `homepage`
(the documentation site). Each owns its formatter, linter, and spelling
configuration. Run commands from the affected workspace so its configuration
applies. The generated `npm/` sidecars under `crates/ferrolex-node` are
artifacts, not authored workspaces.

The binding uses `oxfmt` and a small `oxlint` rule set, the
`correctness` and `suspicious` categories. CI runs both through
`npm run format:check` and `npm run lint`. `npm run test:types` compiles a small
TypeScript consumer of the generated declarations.

`crates/ferrolex-node/.prettierignore` keeps the formatter away from files
regenerated by napi-rs (`index.js` and `index.d.ts`) and the README's generated
family block. CI asserts that native builds leave the declarations unchanged.
Keep the existing native/MSRV, homepage, and README checks when updating tooling.

Use the shared [`project-infra` skill](https://github.com/sebastian-software/project-infra/tree/main/skills/project-infra)
for infrastructure review guidance. Configuration changes belong in reviewed
project PRs, validated through `just gate` and the affected workspace's checks.
Renovate retains the normal shared dependency-update preset.

### README family block

The root README is generated by native mdtheme from `README.md.src`. Sebastian
Software is the outer frame and Ferramenta the inner frame. Edit project prose
in the source, then run `mise run readme:write`; `mise run readme:check` checks
the entire result. See [README themes](docs/readme-theme.md) for installation,
CI, and the pre-push command. These pins and drift checks own README generation.

Published subpackage READMEs retain compact, plain-Markdown family blocks.
`scripts/readme-family.mjs` renders them from the pinned Ferramenta registry
and requires Node and network access:

```sh
node scripts/readme-family.mjs --write
node scripts/readme-family.mjs --check
```

Update `REGISTRY_COMMIT` in that script to adopt a new family revision.
For the root README, update `mdtheme.yaml` and regenerate separately. Commit
pins and outputs together. Never edit generated family text by hand.

`just readme` regenerates the native root README, the registry blocks, and the
crate company footers. `cargo xtask footer` copies the
outer Sebastian footer from the generated root README into the crate READMEs.
See [README and brand standard](docs/readme-standard.md).

## Code provenance

ferrolex is licensed under the Apache License 2.0. Its Hunspell engine is ported from
Apache Lucene, and `NOTICE` says so.

Do not copy, translate, or convert code from projects with an incompatible license, such
as Hunspell, Nuspell, or Spellbook. You may read them to understand their behavior. If
you port code from a compatible project, keep its license header, name the file and the
revision, state that you changed it, and add the project to `NOTICE`.

AI-assisted contributions are reviewed for similarity to other implementations. The
pull-request template asks contributors to confirm these points.

## Dependency policy exceptions

`cargo deny check` enforces dependency licenses, RustSec advisories, duplicate
versions, banned dependency rules, and trusted package sources in CI. Keep the
default policy narrow: dependencies must be compatible with the Apache License 2.0
and originate from crates.io.

If a necessary dependency does not pass, do not suppress the check in CI. Open
an issue that records the crate and version, why it is needed, the relevant
license or advisory assessment, the maintainer who approved it, and an expiry
or removal plan. Add the smallest version-scoped entry to `deny.toml` with that
issue URL and rationale in a nearby configuration comment (license exceptions
do not support a `reason` field); remove it once no longer needed.

### Reviewed cargo-deny license exceptions

There are currently no license exceptions; keep this section as the review
point if a future dependency requires one.

See [ADR-0001](docs/adr/0001-code-provenance-policy.md) for the rationale and
the [GitHub delivery epics](https://github.com/sebastian-software/ferrolex/issues?q=is%3Aissue%20label%3Aepic)
for tracked requirements.

#
