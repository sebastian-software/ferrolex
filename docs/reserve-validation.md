# Ranking on the external spelling reserve

The [grouped ranker](form-ranking.md) improved first hits on German
school writing. Italian results remain uncertain. The earlier
[Wikipedia comparison](wiki-validation.md) tied. Do not extrapolate the
school result to general prose or treat this as a runtime benchmark.

## What changed

On 4,231 examples outside Reddit, the previous rule put 2,842 references
first (67.17%) and the grouped ranker put 2,991 first (70.69%). It fixed
183 misses and displaced 34 correct first choices. Litkey accounts for
132 of the 149 net gains. German gained 145 across 3,971 pairs and Italian
gained four across 260. Italian learner writing and normalization have
different reference conventions. Read the source rows separately.

The automatic Reddit references yielded 1,196 versus 1,233 first hits
on 1,587 rankable inputs. Four other German Reddit inputs passed Ferrolex
spelling checks despite rejection by native Hunspell. Neither rule was
asked to rank them. Counting these as misses for both gives 1,196 versus
1,233 out of the full 1,591. No rejected targets were dropped.

## Paired results

Pool counts references present anywhere in the shared candidate list.
Changed includes switches between two incorrect choices. Delta measures
the change in first hits in percentage points.

| Locale | Source | N | Pool | #421 | #422 | Won | Lost | Changed | Delta (pp) | 95% interval (pp) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| de_DE | dyslist | 188 | 185 | 141 | 146 | 6 | 1 | 10 | +2.66 | +0.00 to +5.41 |
| de_DE | litkey | 3633 | 3485 | 2407 | 2539 | 162 | 30 | 318 | +3.63 | +2.81 to +4.48 |
| de_DE | multilex | 150 | 148 | 92 | 100 | 8 | 0 | 13 | +5.33 | +2.00 to +9.27 |
| de_DE | reddit | 1298 | 1242 | 979 | 1010 | 42 | 11 | 95 | +2.39 | +1.31 to +3.50 |
| it_IT | multilex | 7 | 7 | 5 | 5 | 0 | 0 | 0 | +0.00 | — |
| it_IT | reddit | 289 | 286 | 217 | 223 | 7 | 1 | 15 | +2.08 | +0.34 to +4.15 |
| it_IT | valico | 58 | 58 | 48 | 49 | 1 | 0 | 2 | +1.72 | +0.00 to +5.36 |
| it_IT | valico-silver | 195 | 193 | 149 | 152 | 6 | 3 | 16 | +1.54 | -1.54 to +4.64 |

## Protocol

Verify all eight [frozen files](external-reserve.md) against their row
counts and SHA-256 digests. Account for all 5,822 inputs. Use exact,
case-sensitive reference matches. The audit flag is confined to the
probe example. Ordinary regression probes still fail on invalid pairs.

Fit the unchanged classifier on the 2,084 MERLIN pairs from #422. Reject
case-folded overlap on either side. Use the same candidate lists and the
original two-point margin. Keep the sources separate when collecting
unlabeled original text, including for vocabulary expansion. Subtract
sequences containing the query from local counts. DysList has no sentence
context. Dictionary acceptance is cached by language and intersected
with each source vocabulary. The study assumes access to unlabeled text
from the destination domain. It ships no product change.

The intervals are percentiles of 10,000 paired bootstrap draws per group.
Sample case-folded target words with replacement, keeping their variants
together. Omit intervals below 30 targets. Shared authors, documents and
automatic labeling errors can create additional dependencies. These are
descriptive intervals without adjustment for multiple comparisons.
The reserve has now been evaluated. Changes informed by this report will
need a new independent test.

## Reproduce

Build the [reserve](external-reserve.md#reproduce) first and use a fresh
reserve-run subdirectory. Keep all intermediate data local.

```bash
bash scripts/reserve_study.sh target/catalog-study ../ferrolex-words/frequencies
uv run --no-project --with rapidfuzz==4.0.1 --with scikit-learn==1.7.2 python -B -m unittest discover -s scripts
```

[Runtime and memory measurements](ranking-cost.md)
