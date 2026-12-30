# Historical ranking studies

The [research snapshot](https://github.com/sebastian-software/ferrolex/tree/2b96637ac7a0cd3f6d243a21ef3cb577f9cb990b)
preserves the original scripts, tests and reproduction instructions together.
Use it to investigate a published result. Use the [current Rust workflow](ranking-workflow.md)
to assess changes to the engine. A current run measures the shipping dictionary
API. The studies below also tested classifiers and features that never shipped.

| Question and method | Evidence | Decision |
| --- | --- | --- |
| [Can frequency, context and a second search recover missing words?](catalog-study.md) | 1,368 additional synthetic targets recovered across 39 dictionaries | Keep the exploratory results separate from production scores. |
| [Do features transfer across languages?](catalog-transfer.md) | 1,745 of 1,827 regression targets ranked first in language-disjoint folds | Check observed errors separately before shipping a model. |
| [Do richer features help ten core languages?](core-ranking.md) | 41 more first hits than the control on 7,480 external pairs | Investigate losses by source, especially Italian. |
| [Does wider retrieval help?](core-recovery.md) | 376 additional targets but only three more first hits | Improve ordering before expanding search. |
| [Can a classifier select the first hit?](first-choice.md) | 54 gains and five losses on the learner holdout | Test conservative switches with a [challenger](choice-challenger.md), which gained eight on 2,000 US edits. |
| [Can nearby documents guide ranking?](domain-ranking.md) | The mixed-source model lost six first hits on 407 final English edits | Exclude the mixed-source model. |
| [Do inflection and form search help?](inflection-ranking.md) | Five extra first hits across 229 errors. [Form retrieval](form-candidates.md) recovered 36 of 58 missing targets. | Evaluate the two pools together. |
| [Does joint ranking generalize?](form-ranking.md) | 80 more first hits on MERLIN, a [tie on WikiEdits](wiki-validation.md) and [mixed external results](reserve-validation.md) | Treat learner gains as domain-specific. |
| [What does reranking cost?](ranking-cost.md) | The prototype spent about 6 ms on the second search. The [index](form-index.md) preserved all 5,818 candidate lists. | Measure the native engine separately. |
| [Can a small grouped model run in the engine?](native-choice.md) | Seven wins and 26 losses on external pairs, regression lists and merged words | Remove it. Train future models with merged words. |

## Replay a historical result

Create a separate linked worktree from a clone with the original history.
The snapshot predates the tooling migration. Each study's **Reproduce**
section in that checkout records the commands, prerequisites and earlier
studies it consumes. Follow its source revisions, including the older
dictionary fixtures where specified. The snapshot preserves code, not
external corpora, package registries or timing conditions.

```bash
git worktree add --detach ../ferrolex-research 2b96637ac7a0cd3f6d243a21ef3cb577f9cb990b
cd ../ferrolex-research
```

Keep downloaded text, extracts and trained research models local. The
[external reserve](external-reserve.md) has already informed model decisions.
Future claims about generalization need fresh, unseen data.
