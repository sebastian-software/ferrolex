# External validation on Wikipedia edits

The [grouped ranker](form-ranking.md) and its [predecessor](form-candidates.md)
both put the reference first on 72 of 117 external edits. Four changes
fixed a miss, four displaced a correct suggestion and four switched between
incorrect words. This sample does not confirm the net improvement on MERLIN.
Only eight pairs distinguish the rules by correctness, so the tie is weak
evidence about their relative performance. Keep this ranker experimental.

| Language | Pairs | Target in pool | Previous first | New first | Won | Lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| German | 47 | 33 | 23 | 23 | 1 | 1 |
| Italian | 70 | 64 | 49 | 49 | 3 | 3 |

## Evaluation design

Use the [WikiEdits-MultiGEC snapshot](https://huggingface.co/datasets/lang-uk/WikiEdits-MultiGEC/tree/e97c87e8caa49c12999cdf498252406a2115eae2)
from Kovalchuk, Romanyshyn and Ivaniuk's [OmniGEC study](https://aclanthology.org/2025.unlp-1.17/).
Keep isolated one-token replacements between alphabetic strings, excluding
case-only edits and inputs with multiple targets. Drop a pair if either
side case-folds to an input or target in earlier core, benchmark, pilot,
observed, holdout or inflection samples. Native Hunspell must reject the
input and accept the target. Score exact case-sensitive first hits.

Fit the unchanged classifier on all 2,084 MERLIN pairs and keep the
two-point margin. Generate both candidate pools once per Wikipedia query.
Only the original Wikipedia passages supply local counts and context.
Exclude passages containing the query from its counts. This evaluates
access to unlabeled text from the destination domain. It does not measure
an isolated-word API. The new evaluation labels play no role in training
or tuning. The earlier MERLIN cross-validation totals reproduced.

## Sensitivity check

Wikipedia edits include abbreviations, rewrites and changes of meaning.
After inspecting the main result, we separately counted pairs with
case-sensitive Damerau-Levenshtein distance at most two. The previous
ranker got 69 of 92 right and the new one got 71 (German 21 to 22 of 31,
Italian 48 to 49 of 61). This post-hoc subset is exploratory. The primary
result includes all 117 pairs.

## Reproduce

Run the [previous study](form-ranking.md#reproduce) first. Use the same
local inputs and an unused wiki directory. Keep the corpus and intermediate
data local. The input script verifies the downloaded file by SHA-256.

```bash
curl -fLS 'https://huggingface.co/datasets/lang-uk/WikiEdits-MultiGEC/resolve/e97c87e8caa49c12999cdf498252406a2115eae2/wikiedits_multi_gec.parquet' -o target/catalog-study/wikiedits.parquet
bash scripts/wiki_study.sh target/catalog-study ../ferrolex-words/frequencies
uv run --no-project --with rapidfuzz==4.0.1 python -B -m unittest discover -s scripts
```

[Independent test reserve for future comparisons](external-reserve.md)
