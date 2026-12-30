# Suggestion quality across 35 languages

[Results for all 39 dictionaries](catalog-results.md) · [Earlier calibration](multilingual-ranking.md)

The offline experiment recovered 1,368 more targets in candidate lists.
Reordering alone accounted for 3,097 of the 3,951 additional first-place hits
on synthetic errors. Removing adjacent-word evidence with the other weights
fixed cost 126 first-place hits. These are exploratory measurements.
We examined the synthetic results while developing reversal features.

## Where the approach still fails

- English (GB and US), Spanish, Russian and Vietnamese reached 90% first,
  97% top three and 99% top ten on synthetic errors. Vietnamese uses a
  special sampling rule that makes duplicates especially common.
- Arabic, Bengali, Estonian, Hindi, Korean, Luxembourgish and Dutch cannot
  reach 99% top ten even with perfect ordering of these candidates. Korean
  still misses 91 targets. Inspect segmentation, missing affixed forms and
  script-specific input errors before expanding the search budget.
- In the other 27 dictionaries, at least 990 targets are available but fewer
  than 900 rank first. Collect observed error pairs and evaluate ordering
  separately from retrieval. Finnish needs another untimed run because 387
  of 1,000 searches reached the deadline.
- On the frozen regression pairs, German (CH and DE), US English and
  Brazilian Portuguese lose first-place hits. Austrian German loses one
  top-three hit. Eight external subsets lose first-place hits, including
  17 in the Brazilian Portuguese reserve. Look at these before deciding
  whether a reversal should outrank an existing suggestion.

Keep the production defaults unchanged. A shipping implementation needs
fresh observed errors, regression checks per source, latency and memory
measurements and enforcement of suggestion restrictions. The native spelling
check used here cannot enforce every suggestion rule such as NOSUGGEST.
Review redistribution terms before packaging any derived data.

## Method

The snapshot uses ferrolex b995673 and ferrolex-words c69e9b4, before
[fixture corrections](https://github.com/sebastian-software/ferrolex-words/pull/41).
All engines read the same raw dictionary pairs. Regional dictionaries share
some tests and source text. The 1,827 regression cases include inherited and
synthetic tests. They are the only three-engine comparison here. Ferrolex
used no ranking files and no regression deadline. Native Hunspell used its
internal limits. Lucene 10.6.1 on Java 25 had a one-second cancellation
budget per input. Its 72 cancellations count as misses. These different
limits preclude a speed comparison or a definitive quality ordering.

We made isolated mutations of [FLORES-200](https://github.com/facebookresearch/flores)
(NLLB Team, 2022, CC BY-SA 4.0). We used the first available adjacent words
as context, preserving marks with their base during edits. The mutations
include swaps, omissions, duplication and accent loss. Vietnamese allows
two-character tokens and repeats the final character on unsuitable edits.
Both sides of the regression, earlier catalog training and external pairs
are excluded by language. The generator reserves devtest before dev and
excludes both sides of each pair within the locale. Context words can recur.
Only rejected inputs with accepted targets enter the study. A soft 100 ms
search limit retained partial results on 428 evaluation and 145 development
cases. Counts can vary with hardware and load.

For each locale, 81 weight combinations compete on up to 300 dev examples
(11,631 total), maximizing first, then top-three, then top-ten hits. The
features combine reciprocal rank, word and adjacent-pair evidence, edit
counts learned from dev and bonuses for undoing swaps and repetitions.
Reordering uses the same weights on the first 24 plain suggestions.
Expansion adds up to eight accepted neighbors from deletion signatures
or direct inversions. The external replay uses the same weights with no
sentence context on the [older LibreOffice and LanguageTool exports](multilingual-ranking.md).
Only 23 locales have usable external rows. These curated lists have been
examined before and do not estimate real-world error rates.

Features use the words checkout's Tatoeba counts, up to 50,000 entries
per supported language from [wordfreq 3.1.1](https://github.com/rspeer/wordfreq)
(31 languages), and token and adjacent-pair counts from 32
[Universal Dependencies 2.17](https://universaldependencies.org/download.html)
treebanks. UD test files serve as feature data here. They cannot serve as
independent validation. [File hashes and URLs](../scripts/catalog_ud.tsv)
identify the individual treebanks. Source licenses vary. Keep all inputs,
generated examples and weights local. Only aggregate metrics and search
settings appear in the report.

## Reproduce

Use the pinned words revision in a linked worktree, install its dependencies
and run pnpm build there. Follow the [earlier instructions](multilingual-ranking.md)
through `cargo xtask catalog prepare` with both --office and --rules to prepare
target/catalog-check. Use Java 25, Node 24, uv, Python 3, a C++ compiler
and Rust. From the ferrolex root, choose a new output directory.

```bash
bash scripts/catalog_study.sh ../ferrolex-words target/catalog-check target/catalog-study
python3 scripts/catalog_report.py target/catalog-study >docs/catalog-results.md
python3 -B -m unittest discover -s scripts
```

The [cross-language follow-up](catalog-transfer.md) measures which gains transfer to held-out languages.
