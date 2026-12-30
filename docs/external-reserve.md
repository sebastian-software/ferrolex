# External spelling test reserve

The [Wikipedia comparison](wiki-validation.md) had 117 eligible edits.
This follow-up freezes 5,822 additional pairs across eight groups. No
ranking was scored or tuned on the reserve. Only the builder, source URLs,
digests and aggregate counts are committed. The JSONL stays local.

| Source | Locale | Pairs | Distinct targets | Interpretation |
| --- | --- | ---: | ---: | --- |
| [Litkey](https://www.linguistics.rub.de/litkeycorpus/access.html) | de_DE | 3,633 | 1,671 | Primary school spelling |
| [DysListGerman](https://github.com/Rauschii/DysListGerman) | de_DE | 188 | 118 | Dyslexia, isolated words |
| [VALICO-UD](https://github.com/UniversalDependencies/UD_Italian-Valico) | it_IT | 58 | 56 | Annotated learner errors |
| [MultiLexNorm](https://huggingface.co/datasets/larrylawl/multilexnorm) | de_DE | 150 | 146 | Informal normalization |
| MultiLexNorm | it_IT | 7 | 7 | Informal normalization |
| [Reddit-MultiGEC](https://huggingface.co/datasets/lang-uk/Reddit-MultiGEC) | de_DE | 1,302 | 1,239 | Automatic corrections |
| Reddit-MultiGEC | it_IT | 289 | 277 | Automatic corrections |
| [VALICO silver](https://github.com/ElisaDiNuovo/VALICO-UD_silver) | it_IT | 195 | 164 | Learner and target sentences aligned by ID |

## What this measures

Report each group separately. German school texts dominate the reserve.
Multiple input spellings share a target. Cluster paired comparisons by
target and report wins and losses. Keep the 1,591 automatic corrections
separate from human evidence. Informal normalization can include dialect
or style changes. The small Italian social sample cannot support a
standalone quality claim. None of these groups represents adult prose
in general. Check upstream terms before redistributing any derived data.

## Selection

Use the previous study's case-folded exclusions on both sides, adding
the Wikipedia evaluation and both ferrolex-words typo suites. Keep
alphabetic tokens of 3–24 letters within two lowercase Damerau-Levenshtein
edits. Skip case-only changes, all-caps tokens, triple-letter stretches
in the input and ambiguous corrections within each source. Native Hunspell
must reject the typo and accept the target. For Reddit, limit passages
to 2,000 characters and use isolated replacements. Combine MultiLexNorm
train and test as external material only. Source priority follows table
order. Later groups cannot reuse earlier input or target words.

Each local row includes source, locale, input, target, a hash of the
original token sequence and up to two original neighbors per side.
DysList has no context. The sequence can be a sentence, a post or a
school text. We spot-checked 18 pairs per group except VALICO silver.
The builder removes the same deterministic sample in all eight groups,
including pairs sharing an audited input, target or sequence within
that group. These are candidate references, not individually adjudicated
labels. Independence concerns the named evaluation and training pairs.
Overlap with dictionary vocabularies and unlabeled frequency data is expected.

## Reproduce

Complete [the WikiEdits study](wiki-validation.md#reproduce) first.
Use ferrolex-words at 1766f627ff807edd2d97b89849353d5434cae0b9.
The manifest pins all ten inputs and the expected file records each
output name, pair count, distinct target count and SHA-256 digest.

```bash
set -euo pipefail
root=target/catalog-study
while IFS=$'\t' read -r digest file url; do
  curl -fsSL "$url" -o "$root/$file"
done <scripts/reserve_sources.tsv
uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/external_reserve.py "$root" ../ferrolex-words >"$root/reserve.txt"
cmp scripts/reserve_expected.txt "$root/reserve.txt"
uv run --no-project --with rapidfuzz==4.0.1 python -B -m unittest discover -s scripts
```

[First paired evaluation of the reserve](reserve-validation.md)
