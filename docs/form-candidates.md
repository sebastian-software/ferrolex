# Recovering missing word forms

The [previous experiment](inflection-ranking.md) missed 58 targets entirely
on 229 invalid inflections. The extra search recovered 36 of those targets
(11 German and 25 Italian). Two of the 36 became correct first suggestions,
both in Italian. The other 34 are still ranking misses.

Across all 2,084 German and Italian learner pairs, coverage rose from
1,849 to 1,984. First hits rose from 1,473 to 1,487. Of 30 changes at
rank one, 14 fixed misses and 16 exchanged one incorrect answer for another.
None displaced a correct answer on these data.

All five groups informed development, including the earlier holdout and
the inflection pairs. We inspected misses and adjusted the promotion rule.
These measurements need replication on new data. They do not measure
production performance or gains across the full language catalog.

## Method

Keep all previous candidates. Search even when the first pass already
returned many words. Combine the existing frequency vocabulary with words
in the original MERLIN token tiers for each language. Check lowercase and
capitalized forms against native Hunspell. Retain alphabetic forms of 2–24
letters. For each query, subtract every document containing that token
regardless of case. A form found only in those documents needs independent
frequency evidence to qualify.

Search by Levenshtein distance after lowering case and stripping combining
marks. The radius is half the input length rounded down and clamped to
2–4. Rank by the previous source evidence plus 0.2 times log2(1 + frequency)
and half a point per shared prefix letter up to four letters. Subtract two
points per edit and one for a title-case mismatch. Break ties lexically.
Keep up to 12 distinct additions, excluding the input and existing words.

Only the best addition can displace the previous first suggestion. Fill
an empty list directly. For a single-word winner require the same first
two letters as the input, ignoring case but preserving accents. Matching
folded prefixes also displaced a correct German suggestion in development.
Require a lead greater than five points when the addition is farther away,
or greater than three if it is at least as close. For a split winner use
the three-point margin without a prefix requirement.

The search scans a vocabulary per query. Only the number of additions is
bounded by 12. This offline experiment ships no runtime change or corpus.
Serving it would require an efficient index, latency and memory measurements,
and review of redistribution rights for derived data.

## Reproduce

Run the [inflection study](inflection-ranking.md#reproduce) first with
the same frozen inputs. The earlier ranking is evaluated unchanged.

```bash
uv run --no-project --with rapidfuzz==4.0.1 python -B scripts/form_candidates.py target/catalog-study ../ferrolex-words/frequencies
uv run --no-project --with rapidfuzz==4.0.1 python -B -m unittest discover -s scripts
```

## Paired counts

Prior pool counts targets anywhere in the old list. Added counts newly
recovered targets. Prior and current count first hits.

| Locale | Source | N | prior_pool | added | prior | current | won | lost | changed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| de_DE | holdout | 376 | 334 | 18 | 251 | 253 | 2 | 0 | 5 |
| de_DE | inflection | 108 | 90 | 11 | 61 | 61 | 0 | 0 | 1 |
| de_DE | learner | 500 | 437 | 30 | 348 | 354 | 6 | 0 | 8 |
| it_IT | inflection | 121 | 81 | 25 | 44 | 46 | 2 | 0 | 6 |
| it_IT | merlin | 979 | 907 | 51 | 769 | 773 | 4 | 0 | 10 |

[Follow-up ranking both pools together](form-ranking.md)
