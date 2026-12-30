# Ranking in ten core languages

[Results by source and locale](core-results.md) · [Earlier 35-language study](catalog-transfer.md)

This offline comparison covers German, English, Spanish, French, Italian,
Dutch, Polish, Portuguese, Russian and Swedish. The 14 locale rows share
some examples. Locale selection reflects project priorities. We have no
usage measurements to weight the results.

## Findings

The expanded ranking adds 524 first hits over raw Ferrolex on 7,480 external
pairs (5,856 versus 5,332). The control already accounts for 483 of those
gains. The added features gain 41 overall but lose five first hits against
the control on Italian MERLIN. On the 1,251 paired engine probes, Core and
Control tie at 983 first hits, native Hunspell gets 897 and Lucene gets 826
with 36 cancellations. Deadlines differ, and these are exploratory results.

The synthetic pool initially missed 47 targets, often because an uppercase
initial was deleted. After inspecting these misses, we added an uppercase
initial search and restricted insertions in short capitalized words to
frequent forms. The revised pool contains all 14,000 synthetic targets and
13,994 appear in the first ten. The new search traded eight first hits for
45 additional top-ten hits on that sample. Treat this as development data.

All German and English variants pass the three synthetic thresholds.
The other nine dictionaries miss the first-place goal. Dutch also misses
the top-three goal. No regression suite loses first hits against raw
Ferrolex. Brazilian Portuguese loses one first hit on GitHub and European
Portuguese loses one on rules. There are also top-three losses in Austrian
German and Dutch and top-ten losses on the two English variants.

Keep the production defaults unchanged. Before rollout we need independent
confirmation, including regional Portuguese examples, bounded runtime costs,
suggestion eligibility checks and a distribution review for derived data.
The German learner list still lacks 133 of 500 targets even after expansion.
The Italian list lacks 181 of 979. Better ordering alone cannot recover them.

## What changes

Plain uses raw Ferrolex suggestions. Control uses the previous feature set
on the new pool. Core adds keyboard proximity, three-character frequencies,
prefix and suffix agreement, repeated letters, counts of shared stems and
evidence for splitting a word into two frequent words. These are proxies for
morphology. Both learned models use the same expanded pool, including mark
restoration and surrounding-unit searches for all ten languages. Both have
the same word and adjacent-pair evidence from the earlier study. Only FLORES
supplies neighbors. The earlier published scores used different pools and
training languages, so use Control here to isolate the new features.

Each model trains on nine languages and scores the tenth, keeping regional
variants together. Training uses only development, regression, Office,
reserve and rules rows with a reachable target and at least two candidates.
We exclude all GitHub, TOEFL, MERLIN and FLORES devtest rows from fitting.
Every test row counts, including those with no suggestions.

## Samples

- **devtest and cases** reuse the [frozen study](catalog-study.md) at the
  pre-review words revision. The synthetic goals per 1,000 are at least
  950 first hits, 990 top-three hits and 998 top-ten hits.
- **learner and merlin** cover [TOEFL-Spell](https://github.com/EducationalTestingService/TOEFL-Spell)
  for US English and [MERLIN](https://hdl.handle.net/20.500.12124/59) for
  German and Italian. The Italian pilot retains its original 979 pairs.
- **github** uses a [text-pair export](https://huggingface.co/datasets/chirunder/github_typo_corrections)
  of [GitHub edits](https://github.com/mhagiwara/github-typo-corpus).
  Keep only one lowercase word change in a line with at least seven alphabetic
  tokens. Reject common code delimiters. Lingua estimates the language from
  the corrected line. We require a unique correction per input and at most
  two edits. Language detection, code fragments and intentional word changes
  can still produce noise. Regional attribution comes from dictionary checks,
  not author location.
- For new learner and GitHub samples, exclude inputs and targets from earlier
  evaluation lists. Require native rejection of the input and acceptance of
  the target. Cap each source at 500 pairs per locale in stable hash order.
  Keep all local extracts out of releases.
- **office, reserve and rules** replay previous LibreOffice and LanguageTool
  lists. **reference** repeats up to the first 100 external pairs per locale
  in source order, starting with learner then GitHub. It is a subset, not
  another test population. Native Hunspell has internal limits. Lucene gets
  one second per word and timeouts count as misses. Raw Ferrolex searches
  have no deadline here. This is not a comparison of throughput.

## Reproduce

Use the [previous study inputs](catalog-transfer.md#reproduce) including
target/catalog-study/pilot.candidates and the same words revision. Follow
[observed error extraction](suggestions.md) to download TOEFL and MERLIN.
Use Bash, Node 24, Java 25, Python, uv, Rust and a C++ compiler.

```bash
python3 -B scripts/observed-errors.py target/toefl.tsv target/merlin.zip target/catalog-study/all35
cp target/observed.tsv target/catalog-study/
bash scripts/core_study.sh target/catalog-study target/catalog-check ../ferrolex-words/frequencies >docs/core-results.md
python3 -B -m unittest discover -s scripts
```

The [second search experiment](core-recovery.md) explores short lists and missing learner corrections.
