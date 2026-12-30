# Recovering missing suggestions in core languages

[Counts by locale and source](core-recovery-results.md) · [Baseline and data sources](core-ranking.md)

On 7,480 external pairs the second pass finds 376 additional targets.
Of these, 326 reach the first ten and 99 reach the first three. First
hits move from 5,856 to 5,859 due to three Portuguese ranking decisions.
These are aggregate changes on development data.

| Learner sample | Cases | Reachable before → after | Top ten before → after | First, both runs |
| --- | ---: | ---: | ---: | ---: |
| German | 500 | 367 → 437 | 366 → 417 | 297 |
| Italian | 979 | 798 → 907 | 798 → 886 | 678 |
| US English | 500 | 447 → 469 | 445 → 464 | 380 |

## Method and limitations

Use the same language-disjoint training folds, original candidate features
and classifier as the core benchmark. Check each original feature vector
before replay. The recovery pass considers case variants and forms sharing
the same lowercase spelling after stripping combining marks. For words of
at least four characters with at most five raw suggestions, or uppercase
words of that length, search the frequency vocabulary for up to 24 neighbors
within two edits (three from length eight). Check spelling with native
Hunspell and add at most twelve new candidates per list.

An exploratory run that let new candidates compete for first place and
adjusted rank for capitalization and word length lost 40 external first hits.
The final experiment scores new candidates separately and appends them
after the original list. This helps short lists. It cannot move a recovered
word to the front of a nonempty list.

The Portuguese experiment can restore the first raw suggestion when it
drops a potentially silent consonant, or substitutes one vowel before
another in an infinitive instead of lengthening it. These rules were
developed after examining the Brazilian GitHub and European Portuguese
LanguageTool losses. The two subsets now match plain Ferrolex on first hits
(34/43 and 18/20). One spelling accounts for a gain in both regional lists.
The effect needs confirmation on new examples. No locale/source aggregate
loses first hits against the core model. Synthetic first hits stay at
13,199/14,000.

This is an offline experiment. The vocabulary scan has no serving latency
budget. The spelling check alone cannot guarantee suggestion eligibility.
Production suggestions and dictionary packages remain unchanged. Keep local
exports, including words and labels, out of version control.

## Reproduce

Run the [core study](core-ranking.md#reproduce) first. Use the same frozen
inputs. The new script pins RapidFuzz and scikit-learn.

```bash
bash scripts/core_recovery.sh target/catalog-study ../ferrolex-words/frequencies >docs/core-recovery-results.md
python3 -B -m unittest discover -s scripts
```

The [first-choice study](first-choice.md) evaluates when a recovered candidate should move to the front.
