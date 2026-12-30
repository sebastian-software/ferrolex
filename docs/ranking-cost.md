# Cost of reranking recovered forms

On the [external reserve](reserve-validation.md), reranking after the
second search added 0.613 ms per query at the median and 0.787 ms at
the 95th percentile. The shared second search took about 6 ms on the
two sampled sources. Indexing that search is the first optimization
worth testing. Preserve candidate order and rerun the paired evaluation
when changing retrieval.

## Warm single queries

Times are wall-clock milliseconds in the Python prototype. They exclude
initial spelling checks, first-pass suggestions, prior classifiers, setup,
training and disk I/O. They do not predict end-to-end Rust latency.

| Stage | Calls | Median | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| Candidate features | 17,454 | 0.203 | 0.299 | 0.452 |
| Classifier and decision | 17,454 | 0.407 | 0.497 | 0.588 |
| Full increment over #421 | 17,454 | 0.613 | 0.787 | 0.985 |
| German increment | 15,807 | 0.611 | 0.782 | 1.004 |
| Italian increment | 1,647 | 0.629 | 0.814 | 0.916 |

Three passes over 5,818 inputs reversed order on the middle pass. Up to
12 warmup queries per source preceded measurement. Each single prediction
matched the batched winner and the run reproduced 4,224 correct first
suggestions. Classifying precomputed vectors in one batch per source
averaged 0.082 ms per query, excluding feature computation and selection.
This is throughput, not interactive latency.

## Second search and ranking

The first timing includes retrieval and #421 selection. The second
continues the same timer through #422. Each source uses 128 inputs
selected by ascending SHA-256 of the original spelling, one pass each.
All sampled candidate lists and winners matched the frozen exports.

| Source | Stage | Median ms | p95 ms | p99 ms |
| --- | --- | ---: | ---: | ---: |
| Litkey | Search | 6.128 | 11.912 | 13.346 |
| Litkey | Search and rerank | 6.805 | 12.913 | 14.116 |
| VALICO silver | Search | 6.011 | 11.871 | 14.246 |
| VALICO silver | Search and rerank | 6.792 | 12.585 | 15.060 |

## Memory

The serialized classifier occupied 156,564 bytes using pickle protocol 5.
Deserializing it retained about 432 KiB of traced allocations. Per-query
temporary allocations peaked at a median of 17 KiB and a maximum of
28 KiB across the sampled inputs. These separate tracemalloc runs exclude
untracked native allocations.

Two fresh processes per source measured resident memory after importing
the Python dependencies, after loading and invoking the extra classifier
on 24 candidate vectors, then after constructing the shared search data.
The serialized model was already in memory at the first snapshot.

| Source | Initial RSS (MiB) | Added warm classifier (MiB) | Additional search data and setup (MiB) |
| --- | ---: | ---: | ---: |
| Litkey | 141.9–143.1 | 0.72–0.75 | 121.5–123.0 |
| VALICO silver | 141.3–145.5 | 0.72–0.74 | 87.4–91.7 |

Loading took 0.56–0.61 ms and the first call 1.18–1.29 ms after imports.
RSS includes allocator retention and shared pages. Search setup includes
frequency and pair tables, document counts and the folded vocabulary
index. These structures are shared by both variants. Results depend on
the corpus and machine. Do not add the traced allocations to RSS.

## Reproduce

Run the [reserve validation](reserve-validation.md#reproduce) first.
Use its local feature files and the same MERLIN training inputs. The
measurement used the cached MERLIN vectors. The command regenerates them
outside the timed region. The machine was an Apple M1 Ultra with 64 GiB
of RAM running macOS 27.3.1. Timings are descriptive, not CI thresholds.

```bash
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 uv run --no-project --python 3.12.13 \
  --with rapidfuzz==4.0.1 --with scikit-learn==1.7.2 --with numpy==2.6.0 \
  --with psutil==7.2.2 python -B scripts/ranking_cost.py target/catalog-study ../ferrolex-words/frequencies
```

[Follow-up measurements with indexed retrieval](form-index.md)
