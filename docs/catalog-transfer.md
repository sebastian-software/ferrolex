# Can ranking improvements transfer between languages?

[All 39 dictionaries](catalog-transfer-results.md) · [Previous experiment](catalog-study.md)

The new experiment ranks the target first in 1,745 of 1,827 frozen regression
cases. The plain engine gets 1,693 and the previous experiment got 1,714.
No locale loses first hits against plain ranking on this set. German (DE and
CH) gains one each, while US English and Brazilian Portuguese tie the plain
engine. Austrian German still loses one top-three hit.

On the same 9,709 external pairs, first hits rise from 6,805 to 7,431.
Brazilian Portuguese recovers from 486 to 515 on the reserve, against 503
plain. Vietnamese reaches 65 of 135 on LibreOffice, against 43 plain.
A separate replay on 3,599 MERLIN learner errors in Czech and Italian gains
373 first hits. These are exploratory results on previously examined lists.

## Remaining risks

- Danish, Greek and European Portuguese lose 1, 2 and 1 first hits respectively
  on LanguageTool rules. Greek has only two eligible examples. Persian and
  Dutch lose top-three hits on the reserve and Office lists respectively.
  Romanian loses a top-ten hit on rules.
- Of 39 locales, 30 meet 90% first, 97% top three and 99% top ten on synthetic
  errors, both with and without context. Hindi and Korean still have fewer
  than 990 targets in the pool. Arabic, Estonian, Persian, Croatian, Hungarian,
  Luxembourgish and Turkish need better ordering. Shared regional examples
  and artificial mutations limit generalization.
- The previous experiment reached the targets in five locales. The new
  approach uses a larger candidate budget and learns from more sources.
  Its estimates include manual design choices made after inspecting earlier
  results. No first-place gain here establishes the effect on new user text.
- The experiment leaves production ranking unchanged. It uses expensive
  offline spelling checks, inherits the [time limits and suggestion
  restrictions](catalog-study.md) and needs new validation data before rollout.

## Design

Sort language codes and assign them cyclically to five folds. For each
evaluation fold, train a histogram gradient boosting classifier on the other
28 languages. Regional variants always stay together. Train only on lists
with multiple choices and a reachable label. Include development examples,
regression tests, LibreOffice, LanguageTool and MERLIN from those training
languages. Never train on FLORES devtest. Score every evaluation list,
including empty lists and unreachable targets. Use stable ordering for ties.

The features describe initial rank, counts, adjacent words, edit patterns,
capitalization and candidate shape. A preliminary model also knew whether
context was supplied. That exposed a difference between the datasets and
gave 36,262 synthetic first hits but only 34,526 after removing context.
The final model sees only the adjacent-word score. Removing that score costs
94 first hits (35,650 to 35,556). The context experiment uses synthetic errors
only. A small Vietnamese adjustment favors matching s/x, d/gi and two tone
patterns. These are hypotheses informed by the Office errors, so the change
on that list needs confirmation on independent Vietnamese data.

The search tests capitalization and insertions from 32 common units when
there are at most two original suggestions. Skip this insertion pass when
more than 10% of development searches time out, as happened for Finnish.
In the five locales with the largest retrieval gaps in the earlier study,
also recover missing units using up to 24 neighbors per surrounding pair
and restore marks. Add up to 16 accepted candidates, ordered by frequency.
The reordered column restricts the resulting ranking to original candidates.
The available column counts reachable targets regardless of their position.

## Reproduce

Use the [frozen study inputs](catalog-study.md#reproduce) including the
pre-review words checkout and generate target/pilot.candidates with the
[MERLIN pilot instructions](multilingual-ranking.md). Keep all data local.
The following Bash commands use Python 3 and uv.

```bash
export root=target/catalog-study prior=target/catalog-check
export tables=../ferrolex-words/frequencies
cp target/pilot.candidates "$root/"
mkdir "$root/vectors"
for file in "$root"/bench39/*.cases; do basename "$file" .cases; done |
  xargs -P 5 -n1 bash -euo pipefail -c '
    python3 scripts/catalog_vectors.py "$root" "$prior" "$tables" "$0" >"$root/vectors/$0"
  '
OMP_NUM_THREADS=2 OPENBLAS_NUM_THREADS=1 uv run --no-project --with scikit-learn==1.7.2 \
  python scripts/catalog_transfer.py "$root/vectors" >"$root/results.tsv"
python3 scripts/catalog_transfer_report.py <"$root/results.tsv" >docs/catalog-transfer-results.md
```

The [core language study](core-ranking.md) tests additional features on 14 dictionaries and compares three engines.
