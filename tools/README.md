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
| `cargo xtask pilot MERLIN DICTS WORDS` | Extract the Czech and Italian samples. |
| `cargo xtask prepare core ROOT PRIOR` | Build core probes from the frozen GitHub TSV and catalog data. |
| `cargo xtask prepare first-holdout ROOT` | Exclude previously used English and German words. |
| `cargo xtask prepare inflection ROOT` | Extract German and Italian inflection probes. |
| `cargo xtask prepare reserve-run ROOT` | Verify the eight frozen reserve files before creating probe inputs. |

The corpus tools use the existing native Hunspell checker. See the input
instructions in [suggestions](../docs/suggestions.md). The historical model
experiments have additional dependencies documented alongside their results.

Run `cargo test --locked --manifest-path tools/Cargo.toml` for tool tests.
