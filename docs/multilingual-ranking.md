# Multilingual suggestion ranking

A frequency table alone does not enable ranking. In 1,827 regression cases
across 39 dictionaries, the frequency heuristic moved first-place hits from
1,693 to 1,686 and top-three hits from 1,779 to 1,782. Both orders found
1,798 targets in the first ten. The regional German suites include shared cases.

`HunspellDictionary::with_ranking` accepts a two-letter lowercase language
code with an optional uppercase region (for example `ar` or `it_IT`).
The frequency and weight headers must match the language. Outside `en_US`,
`de_DE` and `de_AT`, it only reorders ordinary candidates. It leaves spelling
acceptance and Lucene compatibility mode unchanged.

To try the Italian or Czech pilot with `with_bundle`, put the matching
`it.freq.tsv` and `it.errors-v2.tsv` beside `it_IT.dic` and `it_IT.aff`,
or use `cs` and `cs_CZ` respectively. The pilot weights ship separately
in [ferrolex-words](https://github.com/sebastian-software/ferrolex-words).
For context, supply matching pair counts to the context API and use
`with_tatoeba_context`. Italian and Czech use weight 0.75 and scale 10.
Other languages without calibration retain the raw score.

## Learner writing and independent regression tests

We used [MERLIN v1.2](https://hdl.handle.net/20.500.12124/59) by Wisniewski
et al. (2014), CC BY-SA 4.0. We kept single alphabetic tokens with an exact
O_Graph alignment and a single correction, removed both sides of dictionary
regression examples and required native Hunspell to reject the typo and
accept the correction. Each case-folded target belongs to one of five folds.
Each fold is scored using a model trained on the other four. Missing
candidates count as misses.

| Locale | Cases | Plain top 1 / 3 | v2 top 1 / 3 | Raw context top 1 / 3 | Discounted context top 1 / 3 |
| --- | ---: | ---: | ---: | ---: | ---: |
| it_IT | 979 | 592 / 720 | 740 / 787 | 737 / 790 | 747 / 789 |
| cs_CZ | 2,620 | 1,633 / 2,008 | 2,029 / 2,156 | 2,035 / 2,158 | 2,038 / 2,157 |

On independent ferrolex-words cases the full Italian model dropped from
148 to 142 first places out of 151, while top-three hits rose from 149 to
150. Both orders got all three Czech cases right. These samples do not
justify enabling either model by default. Learner writing and dictionary
regressions cover different vocabulary. The latter have no sentence context.

## Reproduce with Bash

Build the companion ferrolex-words checkout with `pnpm package` first.
The following commands use its dictionary files and checked-in tables.
The extraction script checks the archive digest. Keep the corpus and
intermediate files under target.

```bash
words=../ferrolex-words
source reference/hunspell/common.sh
mkdir -p target/pilot
curl -fsSL https://clarin.eurac.edu/repository/xmlui/bitstream/handle/20.500.12124/59/merlin-exmaralda-v1.2.zip -o target/merlin.zip
for locale in it_IT cs_CZ; do
  cp "$words/dist/$locale/$locale".{aff,dic} target/pilot/
  awk -v l="$locale" 'NF && !/^#/ {print l "\t" $0}' "$words/languages/$locale/tests/typos.tsv"
done >target/held.tsv
python3 scripts/merlin-pilot.py target/merlin.zip target/pilot "$words"
cargo build --release -p ferrolex-hunspell --example frequency_rank
for set in pilot held; do
  FERROLEX_EXPORT_CANDIDATES=1 FERROLEX_WIDE_EXPORT=1 target/release/examples/frequency_rank \
    target/pilot "$words/frequencies" "target/$set.tsv" >"target/$set.candidates"
done
python3 scripts/learn_errors.py target/pilot.candidates --version 2 --export target/pilot-models
for locale in it_IT cs_CZ; do
  python3 scripts/evaluate_context.py target/merlin.zip target/pilot.candidates \
    --locale "$locale" --pairs "$words/frequencies/${locale%_*}.pairs.tsv"
done
python3 scripts/learn_errors.py target/pilot.candidates --test target/held.candidates \
  --version 2 --reference target/held.order
cargo run --release -p ferrolex-suggest --example replay -- target/pilot-models target/held.candidates >target/rust-held.order
cmp target/held.order target/rust-held.order
```

The training report calls the input order `expanded`. For these two languages
the exporter supplies the plain list because neither uses the expanded index.
