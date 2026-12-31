# Repository tools

Run these commands from the repository root. Cargo builds a private tools
workspace with its own lockfile. Its dependencies stay out of product builds.

| Command | Purpose |
| --- | --- |
| `cargo xtask msrv` | Print the workspace Rust version. Use `--check` to verify its copies or `--sync` to update them. |
| `cargo xtask footer --check` | Verify crate README footers. Omit the flag to update them. |
| `cargo xtask release-check` | Validate coordinated Cargo, npm and Release Please versions. |
| `cargo xtask publish --check` | Package all public crates and verify dependency order and license files. Only the authenticated release job uses `--execute`. |
| `cargo xtask coverage` | Read the LLVM coverage JSON summary on standard input. |
| `cargo xtask fuzz-toolchain` | Print the pinned nightly. |
| `cargo xtask random DIR COUNT [SEED]` | Generate deterministic Hunspell dictionaries for Lucene parity. |
| `cargo xtask measure-search DICTS FREQ` | Run isolated search measurements with /usr/bin/time on macOS or Linux. |
| `cargo xtask observed TOEFL MERLIN DICTS [--score]` | Extract observed spelling errors from verified snapshots. |
| `cargo xtask learn INPUT` | Fit and cross-validate spelling models. Use `--test`, `--version`, `--export`, `--reference` and `--augment` for the held-out comparison. |
| `cargo xtask augment INPUT` | Generate training-only spelling errors. |
| `cargo xtask context MERLIN CASES [EXTRA] --locale CODE --pairs TABLE` | Compare context scores without counting the query document. |
| `cargo xtask report DIR` | Compare plain and bundled results across the catalog, with Hunspell and Lucene on regression pairs. |
| `cargo xtask compare-ranking OLD NEW BUNDLES PAIRS...` | Compare the first suggestions of two `measure_bundle` builds. Use [compare-ranking.sh](../scripts/compare-ranking.sh). |
| `cargo xtask external-pairs CORPORA BUNDLES OUTPUT [TRAINING...]` | Extract misspelled words and phrases from verified snapshots for this comparison. |
| `cargo xtask coverage-report DIR` | Count exact hits and shortlist coverage in unranked exports. |
| `cargo xtask wordfreq ROOT` | Read up to 50,000 words per language from the pinned wordfreq archive. |
| `cargo xtask catalog prepare WORDS OUTPUT [--office DIR] [--rules DIR] [--jobs N]` | Prepare multilingual probes and fit models. Use `--stage inputs` to stop before candidate export. |
| `cargo xtask catalog fit DIR` | Train models from existing exported candidate lists. |
| `cargo xtask catalog grid DIR` | Select priors from development inputs. |
| `cargo xtask catalog calibrate DIR` | Check fixed priors against all suites. |
| `cargo xtask flores ARCHIVE DIR PRIOR` | Generate disjoint FLORES samples. |
| `cargo xtask pilot MERLIN DICTS WORDS` | Extract the Czech and Italian samples. |
| `cargo xtask prepare core ROOT PRIOR` | Build core probes from the frozen GitHub TSV and catalog data. |
| `cargo xtask prepare first-holdout ROOT` | Exclude previously used English and German words. |
| `cargo xtask prepare inflection ROOT` | Extract German and Italian inflection probes. |
| `cargo xtask prepare choice-test ROOT` | Select 2,000 unseen US English edits. |
| `cargo xtask prepare domain-test ROOT` | Reserve a second disjoint US English sample and its final test set. |
| `cargo xtask reserve ROOT WORDS` | Rebuild the external reserve from verified snapshots and prior exclusions. |
| `cargo xtask reserve-context ROOT TABLES` | Collect original documents and validate vocabulary by locale. |
| `cargo xtask prepare reserve-run ROOT` | Verify the eight frozen reserve files before creating probe inputs. |

The corpus tools use the existing native Hunspell checker. See the input
instructions in [suggestions](../docs/suggestions.md). The optional
`datasets` feature adds `github FILE` and `wiki ROOT` for the
[reserve workflow](../docs/ranking-workflow.md). Run
`cargo test --locked --manifest-path tools/Cargo.toml --all-features`
to include the data import tests.
