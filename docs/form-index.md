# Filtering the second candidate search

The [cost study](ranking-cost.md) identified the vocabulary scan as the
largest measured part of the second pass. The reserve study now uses
a Rust index over folded spellings. Python provides the reference search.
The ranking model, edit
radius and maximum of 12 additions stay fixed.

## Why the filter preserves recall

For a query of length n and a candidate of length m, let c count shared
characters with multiplicity, ignoring order. There are n − c excess
characters on the query side and m − c on the other. A single insertion,
deletion or substitution can remove at most one excess on each side.
Levenshtein distance is therefore at least max(n, m) − c.

One bit represents each vocabulary key. Length masks reject impossible
lengths. An occurrence mask records which words contain at least the
first, second or later copy of a character. The filter starts longer
words with a penalty of m − n and adds a miss for every unmatched query
character. RapidFuzz checks the exact distance of survivors. Scoring
reuses that distance and the common prefix across spellings of a key.

## Cost and parity

Both paired runs reproduced all 5,818 candidate lists, scores and
promotion decisions. Wall times in milliseconds include both the
character filter and the scoring changes in the indexed column.

| Run | Metric | Scan | Indexed |
| --- | --- | ---: | ---: |
| 1 | Median | 7.307 | 1.372 |
| 1 | p95 | 26.521 | 8.098 |
| 1 | p99 | 83.784 | 40.340 |
| 2 | Median | 6.639 | 1.309 |
| 2 | p95 | 12.200 | 5.819 |
| 2 | p99 | 17.159 | 9.038 |
| 2 | Median CPU time | 6.629 | 1.300 |

Tail latency varied considerably. The repeat also measured process CPU
time. Summed CPU time fell from 41.61 to 11.19 seconds for all 5,818
searches. The two 128-input samples from the earlier cost study had
median wall times of 6.269 to 1.256 ms on Litkey and 5.788 to 1.722 ms
on VALICO silver in the repeat.

The Litkey index (72,243 keys) added 1.14 MiB and the VALICO silver index
(56,228 keys) added 0.77 MiB. These are retained tracemalloc allocations
beyond the existing key list. Peak traced construction allocations including
the list were 2.84 and 1.98 MiB. Median build time across three iterations
in the repeat was 250 and 178 ms respectively. Reuse the index for a
vocabulary across queries. A single cold lookup cannot amortize this cost.

The comparison alternates which implementation runs first on each
input. Both receive the same prebuilt vocabulary, first-pass results
and context. Timings include retrieval and the #421 promotion decision.
They exclude index construction, earlier suggestion stages and #422
model inference. These are measurements of the offline Python prototype
on an Apple M1 Ultra, not forecasts of native Rust latency.

The replay checks every returned word, score, incumbent score and
promotion against the pre-index search. It also checks the concatenated
candidate lists and selected winners against the #426 exports. The test
suite enumerates every string up to length five over a three-character
alphabet and checks recall against Levenshtein distance at radii 0–4.

## Native reserve search

`ferrolex_suggest::FormIndex` borrows folded strings and returns vocabulary
positions and exact Levenshtein distances in input order. The caller must
fold queries and keys identically. Each length bucket keeps up to 256
occurrence masks. Once full, it treats any missing mask as a possible
match. This bounds mask storage for diverse alphabets. The exact distance
check removes any extra hits before scoring.

The reserve study runs the `form_search` example once per source and locale.
Python sends the key count, one key per line, then one query per line. Each
output line contains position-distance pairs for one query. Python still
prepares the vocabulary, folds text, excludes documents, scores candidates
and applies the ranking model. The regular suggester and Hunspell behavior
are unchanged. No reserve vocabulary or corpus evidence ships in the crate.

One local replay matched all ordered keys and distances from the indexed
Python search across 5,818 inputs. The scan, Python index and native batch
also agreed on scored additions, incumbent scores and promotions. Regenerating
the eight feature sets reproduced the frozen rows.

The eight native batches took 2.46 seconds in total, including process startup,
index construction and transport. Decoding, scoring and promotion took another
5.30 seconds. The indexed Python search including scoring and promotion took
11.26 seconds with its index already built. These are summed wall times from
one replay. The batch shares work for identical folded queries. These numbers
do not estimate individual request latency or the cost of the full ranker.

## Reproduce

Run the [reserve validation](reserve-validation.md#reproduce) to populate
the local inputs. For a comparison with frozen pre-index exports, generate
them at the revision below first. Extract the baseline module into an
empty temporary directory so the benchmark can import it as old_search.

```bash
cargo build --release -p ferrolex-suggest --example form_search
baseline=$(mktemp -d)
git show 9c1b7d9c2d72512ed5d5c148883a621d9e232629:scripts/form_candidates.py >"$baseline/old_search.py"
PYTHONPATH="$baseline" OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 \
  uv run --no-project --with rapidfuzz==4.0.1 --with scikit-learn==1.7.2 \
  --with psutil==7.2.2 python -B scripts/index_cost.py target/catalog-study ../ferrolex-words/frequencies
uv run --no-project --with rapidfuzz==4.0.1 python -B -m unittest discover -s scripts
```
