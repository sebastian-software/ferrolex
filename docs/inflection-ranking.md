# First suggestions for invalid inflections

On 229 previously unused German and Italian inflection errors, first hits
rose from 100 to 105. Four gains came from German and one from Italian.
No correct first suggestion was displaced on this sample. Only five wins
separate the rules. Both samples come from MERLIN, so this gives limited
evidence about other sources or ordinary spelling errors.

## Paired results

Pool counts targets anywhere in the candidate list. Initial, prior and
current count first hits for [the challenger](choice-challenger.md),
[the previous source weights](domain-ranking.md) and the revised weights.
Wins and losses compare current with prior.

| Locale | Source | N | pool | initial | prior | current | won | lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| de_DE | holdout | 376 | 334 | 241 | 250 | 251 | 1 | 0 |
| de_DE | inflection | 108 | 90 | 49 | 57 | 61 | 4 | 0 |
| de_DE | learner | 500 | 437 | 333 | 345 | 348 | 5 | 2 |
| it_IT | inflection | 121 | 81 | 40 | 43 | 44 | 1 | 0 |
| it_IT | merlin | 979 | 907 | 740 | 763 | 769 | 8 | 2 |

The two inflection rows are the test. The other three rows, including the
old holdout, are development data. Of 124 remaining test misses, 58 lack
the target entirely and 66 place it lower in the list.

## Selection

Keep the previous candidate lists, classifiers, score margin and document
exclusions. On the 1,855 spelling pairs, compare five weights for the log
word count and four for adjacent pairs. The two highest totals tie at
1,368. Pick 0.6 and 1 because they lose fewer correct answers (4 versus
11). This replaces 0.4 and 2 in this offline study only.

Use the same pinned MERLIN v1.2 archive and exact token alignments as
the spelling study. Select G_Inflect_Inexist annotations with unambiguous
single-word alphabetic corrections. Exclude both sides of earlier learner,
pilot and core pairs and benchmark splits across regional variants after
case folding. Native Hunspell must reject the input and accept the target.
Documents can overlap with earlier experiments. Keep the two languages
separate and omit the entire evaluation language during classifier fitting.
No new training data or runtime settings ship.

## Reproduce

After [the source study](domain-ranking.md#reproduce), use a fresh
inflection directory. Run from the repository root with the existing
target/hunspell/check helper. The grid reads only the earlier scores.

```bash
python3 -B scripts/inflection_report.py target/catalog-study ../ferrolex-words/frequencies --grid
bash scripts/inflection_study.sh target/catalog-study ../ferrolex-words/frequencies
python3 -B -m unittest discover -s scripts
```

## Development grid

| Word | Pair | N | pool | initial | prior | current | won | lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0.2 | 1 | 1855 | 1678 | 1314 | 1358 | 1339 | 7 | 26 |
| 0.2 | 2 | 1855 | 1678 | 1314 | 1358 | 1349 | 5 | 14 |
| 0.2 | 3 | 1855 | 1678 | 1314 | 1358 | 1342 | 7 | 23 |
| 0.2 | 4 | 1855 | 1678 | 1314 | 1358 | 1338 | 7 | 27 |
| 0.4 | 1 | 1855 | 1678 | 1314 | 1358 | 1355 | 4 | 7 |
| 0.4 | 2 | 1855 | 1678 | 1314 | 1358 | 1358 | 0 | 0 |
| 0.4 | 3 | 1855 | 1678 | 1314 | 1358 | 1353 | 5 | 10 |
| 0.4 | 4 | 1855 | 1678 | 1314 | 1358 | 1346 | 7 | 19 |
| 0.6 | 1 | 1855 | 1678 | 1314 | 1358 | 1368 | 14 | 4 |
| 0.6 | 2 | 1855 | 1678 | 1314 | 1358 | 1366 | 15 | 7 |
| 0.6 | 3 | 1855 | 1678 | 1314 | 1358 | 1363 | 18 | 13 |
| 0.6 | 4 | 1855 | 1678 | 1314 | 1358 | 1351 | 20 | 27 |
| 0.8 | 1 | 1855 | 1678 | 1314 | 1358 | 1368 | 21 | 11 |
| 0.8 | 2 | 1855 | 1678 | 1314 | 1358 | 1366 | 23 | 15 |
| 0.8 | 3 | 1855 | 1678 | 1314 | 1358 | 1360 | 27 | 25 |
| 0.8 | 4 | 1855 | 1678 | 1314 | 1358 | 1354 | 27 | 31 |
| 1 | 1 | 1855 | 1678 | 1314 | 1358 | 1361 | 27 | 24 |
| 1 | 2 | 1855 | 1678 | 1314 | 1358 | 1359 | 30 | 29 |
| 1 | 3 | 1855 | 1678 | 1314 | 1358 | 1353 | 34 | 39 |
| 1 | 4 | 1855 | 1678 | 1314 | 1358 | 1352 | 34 | 40 |

[Follow-up search for missing forms](form-candidates.md)
