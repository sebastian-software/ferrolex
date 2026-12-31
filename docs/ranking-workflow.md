# Measuring dictionary suggestions

[Current comparison by locale](bundle-results.md) · [Research archive](ranking-history.md)

On 1,827 regression pairs the bundle ranked 1,700 targets first, eight
fewer than plain import. Austrian German lost six, German lost three and
US English lost one. Spanish and Russian gained one each. On 39,000
synthetic errors the bundle gained 761 first hits. The two samples answer
different questions. Keep the regression losses visible when tuning.

## Check a change of the ranking

Compare every change with all samples at once, because a gain in one of them can
hide a loss in another. This needs unpacked [bundles](suggestions.md#dictionary-bundles-with-learned-ranking)
such as `target/bundles/en_US`.

```bash
scripts/fetch-dictionaries.sh target/bundles en_US de_DE de_AT
bash scripts/compare-ranking.sh origin/main target/bundles \
  ../ferrolex-words/languages/{en_US,de_DE,de_AT}/tests/typos.tsv target/external/*.tsv
```

The script builds both revisions, always includes the samples in `tests/data`, and
prints the first places won and lost by sample and locale, followed by the lost
pairs. It only counts the blind and independent pairs, since nobody should tune on them.

- **Regression:** `misspellings`, `misspellings-holdout`, `phrases`, `regional`,
  `swaps`, and the typos of ferrolex-words. Look at every loss.
- **Blind:** `misspellings-blind` and `misspellings-independent`. Expect no losses,
  and do not adjust a rule until they fit.
- **External:** errors from learner essays, school texts, tweets and Reddit. They
  show whether a rule for synthetic errors also helps in real texts.

Extract the external pairs once. The first command downloads the
[pinned corpora](../scripts/reserve_sources.tsv), about 100&nbsp;MB. The last arguments
are the [training pairs](suggestions.md#observed-spelling-errors-in-learner-writing),
whose words are left out.

```bash
mkdir -p target/corpora
while IFS=$'\t' read -r _ file url; do
  curl -fsSL --retry 3 "$url" -o "target/corpora/$file"
done <scripts/reserve_sources.tsv
source reference/hunspell/common.sh
cargo xtask external-pairs target/corpora target/bundles target/external \
  target/observed.tsv target/pilot.tsv
```

CI only checks the blind and regression samples in `tests/data`, and only how many first
places there are. After an improvement, raise the minimum in
[bundles.rs](../crates/ferrolex-hunspell/tests/bundles.rs).

## Compare all 39 dictionaries

Use Rust, Bash, Node, Java 25 and a C++ compiler. Build the adjacent
ferrolex-words checkout with `pnpm build`. Follow the [calibration instructions](multilingual-ranking.md#repeat-both-rounds)
through the catalog preparation step, including LibreOffice and LanguageTool.
Run from the ferrolex root with a fresh output directory.

```bash
words=../ferrolex-words
prior=target/catalog-check
root=target/catalog-study
bash scripts/catalog_study.sh "$words" "$prior" "$root"
cargo xtask report "$root/bench39" >target/bundle-results.md
```

The report pairs the same typo and target across engines. **Plain** imports
the affix and dictionary alone. **Bundle** calls the regular bundle loader,
which can use matching model files where available. Neither run supplies
neighboring words. The score counts exact, case-sensitive matches. The
reference engines run only on regression pairs. Timed searches can vary
with machine load. Regional variants share some examples.

The checked-in run uses ferrolex-words
[1766f62](https://github.com/sebastian-software/ferrolex-words/tree/1766f627ff807edd2d97b89849353d5434cae0b9)
and the engine from [#431](https://github.com/sebastian-software/ferrolex/pull/431).
Its [grouped choice](native-choice.md) for German and Italian has since been
removed, so these two languages can differ in a new run.
The [older catalog experiment](catalog-study.md) used different fixtures
and an experimental ranker. Keep its tables separate.

## Rebuild the external reserve

For the frozen exclusions, prepare a separate catalog and calibration run
using the [original fixture revision](https://github.com/sebastian-software/ferrolex-words/tree/c69e9b4bcbc62625a1d9f318ea177c0c1aaaa858)
in a linked words worktree. Use the newer words revision above for the
final regression exclusions. The two revisions serve different purposes.

Generate `target/pilot.candidates` with the [MERLIN instructions](multilingual-ranking.md#reproduce-with-bash).
Download TOEFL and MERLIN as described in [observed errors](suggestions.md).
Set the two directories below to your frozen runs. The importers check
the GitHub and WikiEdits Parquet snapshots before extracting pairs.
Only this step needs the optional Rust language models and Parquet reader.

```bash
root=target/frozen-study
prior=target/frozen-check
cargo xtask observed target/toefl.tsv target/merlin.zip "$root/all35"
bash scripts/prepare_reserve.sh "$root" "$prior" ../ferrolex-words
bash scripts/core_recovery.sh "$root"
```

The scripts rebuild the earlier splits in order to exclude every previously
used spelling. They verify the eight expected file digests and case counts
before replay. A mismatch requires investigation. Keep the reference
manifest fixed. The coverage tables show the plain engine's shortlist.
The replay and training of the removed [grouped choice](native-choice.md) for
German and Italian and the archived classifier reports are available from the
[research snapshot](ranking-history.md).

## Measure search costs

Build the release example and run the [measurement driver](../tools/README.md)
on macOS or Linux. It repeats six modes in reverse order, using a fresh
process per measurement and reporting peak resident memory.

```bash
cargo build --release -p ferrolex-hunspell --example frequency_rank
cargo xtask measure-search "$root/all35" ../ferrolex-words/frequencies
```

Keep corpora and derived inputs under target. Publish only aggregate results.
