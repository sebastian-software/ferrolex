# When to change the first suggestion

[Paired results by source and locale](choice-results.md) · [Previous ranking](first-choice.md)

On 2,000 additional US English GitHub edits the experiment changed 13 first
choices. Nine changes fixed a miss, one displaced a correct suggestion and
three exchanged one incorrect word for another. First hits rose from 1,748
to 1,756. This is a small gain on one source and language.

On the 7,480 earlier external pairs, first hits increased from 6,020 to
6,068. Of 122 changes, 63 fixed misses and 15 lost first hits. No locale
lost first hits in aggregate on that set. Portuguese accounted for 22
net gains across Brazil and Portugal. The earlier learner holdout gained
18 first hits. On synthetic errors, both English variants, Spanish, Russian
and Swedish lost one or two hits each, despite a net gain of three overall.

## Decision rule

Keep the previous candidate pool and two models. Fit a third classifier on
the expanded features plus edit distance after case and accent folding,
distance after collapsing repeated letters, and evidence about word shape,
prefixes, suffixes and containment. Include eligible learner and GitHub
pairs from other languages in training. Each fold excludes the entire
evaluation language, including regional variants. Neither the additional
English sample nor the earlier German and English holdout trains any model.

Keep Portuguese spelling overrides and previous winners that directly undo
a swap, a repetition or a case or accent difference. Otherwise give the
third model 75% of the weight and divide the rest equally between the two
earlier models. Retain the previous adjacent-word evidence. Change first
place only when the lead exceeds 0.6 in model score units. These scores
are not probabilities. This study measures only the first suggestion.

## Evidence and limits

We explored weights and decision margins on the earlier samples, including
the earlier holdout. Treat those results as development measurements.
The additional sample uses the [same GitHub source](core-ranking.md) and
the US dictionary. Exclude inputs and targets from both English core suites,
the synthetic development and evaluation sets, regression pairs and the
observed English learner data. Keep unambiguous single-word edits within
two changes where native Hunspell rejects the input and accepts the target.
Select 2,000 by stable hash order. The decision rule was fixed before
scoring this set. Documents may overlap and some edits may change meaning.

The report checks that every previous input, candidate pool, label and
both original model scores match the frozen export. No new dictionaries
or production ranking options ship. The extra classifier requires latency
and memory measurements, and further languages need independent validation.

## Reproduce

Run the [previous study](first-choice.md#reproduce) first. Use the same
local inputs and an unused target/catalog-study/choice-test path. Keep
the intermediate word lists and scores local.

```bash
bash scripts/choice_study.sh target/catalog-study ../ferrolex-words/frequencies >docs/choice-results.md
python3 -B -m unittest discover -s scripts
```

[Follow-up study using counts from original texts](domain-ranking.md)
