# Can original text improve the first suggestion?

[Paired counts by source and locale](domain-results.md) · [Baseline](choice-challenger.md)

Keep the new evidence only for single-language MERLIN documents in this
experiment. Across 7,480 external edits, first hits rose from 6,068 to
6,103 (42 wins and seven losses). German gained 12 and Italian gained 23.
The 376 German edits in the earlier holdout gained another nine. All
other sources keep their previous first choices by design.

The [rejected mixed-source experiment](domain-mixed-results.md) gained
56 on the earlier external set but lost 13 on the English pilot and
six on the final 407 English edits (nine wins, 15 losses). We excluded
GitHub after seeing those results. No untouched sample yet validates the
German or Italian gains.

## Data and decision

Keep the previous candidate lists, classifiers and Portuguese override.
For GitHub, count words and adjacent word pairs in distinct original lines
of up to 500 characters. For German and Italian MERLIN, count them within
token tiers, separately by language. Punctuation breaks adjacency. Exclude
every line (GitHub) or document (MERLIN) containing the query as a token,
ignoring case. Use the same unambiguous original neighbors as before.
A two-word candidate can match a pair, but gets no three-word evidence.
No corrected text enters these counts.

Average the first two model scores with weights of 25% each and give the
challenger 50%. Add 1.5 times the existing context score, 0.4 times
log2(1 + source count) and twice the same context function applied to
source counts. The rejected experiment also uses GitHub, which mixes languages. Outside English, limit the log
frequency to two plus log2(1 + language frequency). This reduces the
influence of common English words on candidates in other languages.

Require both a higher source bonus and a total score more than one point
above the previous winner. For English GitHub edits, also require more
occurrences with the observed neighbors. Keep the previous ranking for
sources without original text.

## Evaluation

The earlier suites, including "fresh" and "holdout", informed the weights
and thresholds. The pilot uses the next 2,000 eligible US English pairs
after excluding both sides of the earlier English samples. Without the
English neighbor requirement the pilot lost two first hits (61 wins,
63 losses). We added that requirement after seeing the pilot, then scored
all 407 remaining eligible pairs sharing neither input nor target with
the pilot, using case-insensitive exclusions. Only "final" tests the
rejected mixed-source rule on unseen pairs.

These counts use other original texts from the evaluation corpus. Lines
can share a project, and the final sample comes from the same source.
Independent multilingual data, rights to redistribute derived counts and
runtime costs still need review. This study ships no model or word lists.

## Reproduce

Run the [baseline](choice-challenger.md#reproduce) first. Use the same
inputs and an unused target/catalog-study/domain-test path.

```bash
bash scripts/domain_study.sh target/catalog-study ../ferrolex-words/frequencies >docs/domain-results.md
python3 -B scripts/domain_report.py target/catalog-study ../ferrolex-words/frequencies --mixed >docs/domain-mixed-results.md
python3 -B -m unittest discover -s scripts
```

[Follow-up on unseen German and Italian inflections](inflection-ranking.md)
