# Choosing the first suggestion

[Paired counts for 14 dictionaries](first-choice-results.md) · [Recovery baseline](core-recovery.md)

On 1,867 additional learner pairs, 54 previous misses became first hits and
five previous first hits were lost. German gained 32 net hits on 376 pairs.
US English gained 17 on 1,491. Thirteen wins came from suggestions that the
previous search appended to the list. The pool did not change.

The 7,480 previously examined external cases gained 161 net first hits.
Russian lost one on GitHub and French broke even overall, with two losses on
Office offset by other gains. Swedish lost one on synthetic errors. All
1,465 prior first hits on regression fixtures survived and six more were
correct. Production behavior remains unchanged. This experiment needs
independent validation outside German and US English and measurements of
latency, memory and suggestion eligibility before deployment.

## Experiment

Keep the previous model and train a second classifier on expanded lists,
using the same source restrictions and holding out the entire language,
including all regional variants. The new features identify second-pass
candidates, capitalization patterns and the distance from the best frequency,
context, edit and character-trigram evidence within each list. The baseline
check compares the sample size and previous first-hit count for every source
and locale to the recovery run.

Average the two decision scores and add 1.5 times the adjacent-word score.
For each side this is log2(1 + pair count × 100 / (100 + word count)).
Use the same frequency sources as the [catalog study](catalog-study.md).
Only the selected word moves to the front. Preserve the baseline order on
ties and keep its Portuguese override. The report shows the blend before
adding new neighbor evidence and the final first hits. Top-three and top-ten
deltas count net changes after promotion.

We tested multiple weights on the existing suites, then fixed this choice
before scoring the additional learner sample. The external total includes
GitHub edits, learner pairs, Italian MERLIN, Office, reserve and rules.
The remaining TOEFL and German MERLIN pairs from the [observed-error
extract](suggestions.md) form the additional sample. Exclude both sides
of every existing pair in that language, case-insensitively. These are new
pairs for this comparison from familiar corpora. They may share documents.
Regional and repeated examples limit any inference about general usage.

Neighbor extraction uses only the original GitHub lines and original MERLIN
token tiers. A spelling must have one unique pair of neighbors in the source.
Punctuation breaks adjacency. TOEFL has no sentence context in this export.
Without usable context the extra term is zero. Existing synthetic context
features are unchanged. Keep all intermediate text and model scores local.

## Reproduce

Run the [recovery study](core-recovery.md#reproduce) first. Use the same
frozen words revision, local MERLIN archive, Python with uv, Bash and
the release build of catalog_probes. Use a fresh first-holdout directory.

```bash
cp target/merlin.zip target/catalog-study/
bash scripts/first_study.sh target/catalog-study ../ferrolex-words/frequencies >docs/first-choice-results.md
python3 -B -m unittest discover -s scripts
```

The [follow-up evaluation](choice-challenger.md) tests when to replace the first suggestion.
