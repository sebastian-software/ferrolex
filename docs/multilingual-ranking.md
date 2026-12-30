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

## Synthetic screening across the remaining 31 languages

The experiment covers 32 locales. Both Portuguese dictionaries contribute
to one model. Only Polish, Slovak and Turkish passed the initial screen.
See [the second screen](#calibration-and-fresh-examples) for current pilots. To opt in,
put the matching v2 model and frequency file beside the dictionary before
calling `with_bundle`. For example, use `pl.errors-v2.tsv`, `pl.freq.tsv`,
`pl_PL.aff` and `pl_PL.dic`. These pilots use ordinary suggestions and
no context calibration. The default archives contain no pilot weights.

We generated up to 800 examples per locale from Tatoeba counts in
[ferrolex-words at 1c075a5](https://github.com/sebastian-software/ferrolex-words/tree/1c075a5).
The generator uses deletions, transpositions, repeated keys and loss of
decomposable Greek or Latin accents. It keeps combining marks with their
base for whole-unit edits. These operations approximate typing errors.
They do not estimate how often speakers actually make them.

We exclude both sides of dictionary tests across regions, reject accepted
typos and require accepted targets. Fold zero of the case-folded target
hash stays outside training. We also exclude overlapping input words.
Of 16,732 training rows, 14,135 had a choice of candidates and a correct
answer in the first ten. The v2 fit uses those lists without augmentation.
The synthetic holdout favors words with known frequencies.

The external screen uses [LibreOffice AutoCorrect](https://github.com/LibreOffice/core/tree/libreoffice-25.2.0.3/extras/source/autocorr/lang).
The XML stays local. We remove generated vocabulary, retain alphabetic
single-word changes of 3 to 20 letters, sample up to 400 distinct pairs
per locale by hash and apply the same dictionary eligibility checks.
These curated substitutions may include style preferences. They are
not a sample of user traffic. No AutoCorrect pairs enter training.

The exploratory rule requires at least 100 eligible external examples and
a first-place improvement in every region. First-place and top-three counts
must never decrease on any of the three suites. We chose the screen after
exploring the data. Treat its results as model selection, not an unbiased
estimate of future gains. A second fit suppressing frequency and table
membership got 2,928 external first places versus 3,005 for the full fit
and 3,244 for plain suggestions. Only the full fit is used below.

### Reproduce the screen

Use Python 3.10 or later and Bash. Build ferrolex-words with `pnpm build`
in the adjacent checkout first. Use a fresh output directory to avoid
mixing different runs. Keep the downloaded XML, exported lists and
experimental weights local. See the frequency file headers for attribution.

```bash
mkdir -p target/office
base=https://raw.githubusercontent.com/LibreOffice/core/libreoffice-25.2.0.3/extras/source/autocorr/lang
for lang in bg da el es fa fi fr hr hu ko lb-LU lt nl pl pt-BR pt-PT ro ru sk sl sv tr vi; do
  curl -fsSL "$base/$lang/DocumentList.xml" -o "target/office/$lang.xml" || exit 1
done
cargo build --release -p ferrolex-hunspell --example frequency_rank
python3 scripts/catalog_ranking.py ../ferrolex-words target/catalog-run --office target/office >target/catalog-scores.txt
cargo run --release -p ferrolex-suggest --example replay -- target/catalog-run/models target/catalog-run/cases >target/catalog-rust.txt
cmp target/catalog-run/order target/catalog-rust.txt
```

Each score row gives locale, suite, cases, first-place hits before and
after ranking, then top-three hits before and after. The fit rows give
training and usable counts. Without `--office` the local experiments
still run and the screen withholds every model. The replay compares
the complete exported order for all 9,454 cases, including empty lists.

## Calibration and fresh examples

The 4,321 AutoCorrect observations above now serve as development data.
We maximized correct first suggestions across 96 settings. The grid
adds 0, 2, 4, 6, 8 or 12 to the rank coefficient, scales the unseen
coefficient by 0, 0.25, 0.5 or 1 and adds 0, 1, 2 or 4 to the frequency
coefficient. The winning setting adds 8 / (1 + zero-based rank) and
0.5 × log2(count) to the original score and preserves the unseen penalty.
This favors the original ordering when edit evidence is weak.

We fixed those values before evaluating new rows. New probes exclude
both sides of all generated, dictionary and initial AutoCorrect examples
across regional variants. We sample up to 1,200 additional AutoCorrect
pairs per locale and then up to 1,200 literal LanguageTool examples or
replacements with at most two edits, excluding the selected AutoCorrect
vocabulary in that locale. We reject ambiguous inputs, accepted spellings
and unknown targets. LanguageTool rule files and AutoCorrect lists remain
local. Their examples are curated and may include editorial preferences.

On 5,388 fresh locale cases the original models scored 3,178 first places,
plain ranking scored 3,561 and calibrated models scored 3,716. The latter
won 285 cases and lost 130 against plain ranking. Top-three hits increased
from 4,426 plain to 4,468 calibrated. These totals include every evaluated
model, even those withheld from distribution. Regional observations can
share words. These are replay scores, not estimates of user traffic.

We then selected pilots using these results. In addition to the initial
criteria, each locale needs at least 50 fresh cases, a net first-place gain
and no top-one or top-three regression on either fresh source. Spanish,
French, Polish, Russian and Turkish qualify. Slovak retains its initial
uncalibrated pilot because no fresh examples survived filtering. No model
is added to the default archives.

### Repeat both rounds

Use the same LibreOffice download and build steps above. Download the
[LanguageTool rule files](https://github.com/languagetool-org/languagetool/tree/405c1b59b28669ac40113db1f516e2d14543f4e4/languagetool-language-modules)
with Bash. Keep the original file headers. Use a new output directory.

```bash
mkdir -p target/rules
base=https://raw.githubusercontent.com/languagetool-org/languagetool/405c1b59b28669ac40113db1f516e2d14543f4e4/languagetool-language-modules
for lang in ar da el es fa fr lt nl pl pt ro ru sk sl sv uk; do
  files=(grammar.xml)
  case "$lang" in
    ar) files+=(replaces.txt) ;;
    el|es|fa|fr|nl|pl|pt|ro|ru|uk) files+=(replace.txt) ;;
  esac
  for file in "${files[@]}"; do
    curl -fsSL "$base/$lang/src/main/resources/org/languagetool/rules/$lang/$file" -o "target/rules/$lang.$file" || exit 1
  done
done
run=target/catalog-check
python3 scripts/catalog_ranking.py ../ferrolex-words "$run" --office target/office --rules target/rules
python3 scripts/catalog_calibration.py "$run" --grid
python3 scripts/catalog_calibration.py "$run"
cargo run --release -p ferrolex-suggest --example replay -- "$run/calibrated" "$run/calibrated/cases" >"$run/rust-order"
cmp "$run/calibrated/order" "$run/rust-order"
```

The grid prints `(8, 1, 4)`. The second command uses the frozen setting
regardless of the grid output. Check for 14,842 replay rows. Only models
marked `pass` are candidates for the new standalone downloads.

See the [35-language study](catalog-study.md) for the next round of candidate retrieval and ranking experiments.
