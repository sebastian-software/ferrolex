# Ranking both candidate pools together

Across the 2,084 German and Italian MERLIN pairs from the
[second search](form-candidates.md), first hits rose from 1,487 to 1,567.
The new rule fixed 88 misses and displaced eight correct suggestions. The
other 56 switches exchanged one incorrect word for another. All candidate
lists stayed fixed.

Of the 135 targets recovered by the second search, 25 now rank first,
up from 14. For the 36 recovered inflections, the count rose from two
to six. All six are Italian. None of the 11 recovered German inflections
ranked first. German inflections gained two net hits elsewhere in the
original lists.

## Method and limits

Score every original and additional candidate together. The previous
rule considered only the highest scoring addition against the incumbent.
The classifier uses edit distances with and without accent folding, shared
prefixes and suffixes, case, length, frequency and neighboring words.
The source counts exclude documents containing the query. The classifier
does not receive the source label, the previous winner or the target index.

For five-fold evaluation, connect each input to its correction after case
folding, including indirect links. Assign each connected component to one
fold by hashing its smallest member. Train on four folds and score the
fifth, rotating until every input has one prediction. Each training fold
can contain both languages. These exclusions apply to the new classifier.
The previous winner comes from the earlier experiments.

Change the winner only if the best candidate leads it by more than two
classifier score units. We compared margins from zero to three and favored
fewer losses. A margin of one gained 85 net hits but lost 25 previously
correct answers. An earlier language-disjoint run at that margin lost five
net hits on German inflections. We used these results to choose the
training split and threshold, so all groups are development data. Even
the group named holdout has informed tuning. The documents can overlap.
Independent evaluation and serving costs remain open. No model or runtime
option ships with this offline study.

## Reproduce

The [original instructions](https://github.com/sebastian-software/ferrolex/blob/2b96637ac7a0cd3f6d243a21ef3cb577f9cb990b/docs/form-ranking.md#reproduce)
use the [archived research code](ranking-history.md). For current dictionary
measurements, use the [Rust workflow](ranking-workflow.md).

## Paired first hits

The extra columns count correct first suggestions from the second search.
Changed includes switches between two incorrect words.

| Locale | Source | N | prior | current | won | lost | changed | prior_extra | current_extra |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| de_DE | holdout | 376 | 253 | 264 | 13 | 2 | 24 | 2 | 4 |
| de_DE | inflection | 108 | 61 | 63 | 4 | 2 | 9 | 0 | 0 |
| de_DE | learner | 500 | 354 | 363 | 11 | 2 | 27 | 6 | 6 |
| it_IT | inflection | 121 | 46 | 56 | 10 | 0 | 23 | 2 | 6 |
| it_IT | merlin | 979 | 773 | 821 | 50 | 2 | 69 | 4 | 9 |

[External validation on German and Italian Wikipedia edits](wiki-validation.md)

See [native first suggestions](native-choice.md) for the model used by dictionary bundles.
