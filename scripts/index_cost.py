"""Replay the second search against the frozen reserve exports."""

import json
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path
from statistics import median
from time import perf_counter_ns as clock
from time import process_time_ns

from catalog_study import counts
from catalog_vectors import fold
from form_candidates import index_docs, promote, retrieve, search_index
from form_index import FormIndex, NativeBatch
from inflection_report import rank_rows
from ranking_cost import summary
from reserve_report import split


def footprint(index):
    durations = []
    for _ in range(3):
        start = clock()
        keys = FormIndex(index)
        durations.append(clock() - start)
        del keys
    import tracemalloc

    tracemalloc.start()
    measured = FormIndex(index)
    retained, peak = tracemalloc.get_traced_memory()
    tracemalloc.stop()
    # The previous search already held this list of references.
    return (
        len(measured),
        median(durations) / 1e6,
        retained - sys.getsizeof(measured.keys),
        peak,
    )


def run(root, tables):
    # Extract the pinned pre-index module as described in docs/form-index.md.
    import old_search

    folder = root / "reserve-run"
    groups, _ = split(root)
    times = defaultdict(list)
    for (locale, source), group in sorted(groups.items()):

        def documents(_root, src=source, lang=locale):
            if src != "dyslist":
                with (folder / f"{src}-{lang}.jsonl").open() as stream:
                    for doc in map(json.loads, stream):
                        yield lang, [doc]

        rows = json.loads((folder / f"{source}-{locale}.features").read_text())
        docs = index_docs((seq for _, seq in documents(root)), {r[-1] for r in rows})
        freq, _ = counts(root, tables, locale[:2])
        original = list(rank_rows(root, tables, [r for r, _ in group], documents))
        valid = set((folder / f"{locale}.valid").read_text().splitlines())
        index, keys = search_index(root, locale, freq, docs, valid)
        queries = [fold(r[-1]) for r in rows]
        start = clock()
        batch = NativeBatch(index, queries)
        print(locale, source, "native batch ms", (clock() - start) / 1e6, flush=True)
        if source in ("litkey", "valico-silver"):
            print(locale, "keys, build ms, added bytes, peak bytes", footprint(index))
        sample = set(
            sorted(
                range(len(rows)), key=lambda i: sha256(rows[i][-1].encode()).digest()
            )[:128]
        )
        for i, (r, ref) in enumerate(zip(original, rows, strict=True)):
            _, _, x, old, _, _, _, current, *_ = r
            winner = old[current] if current >= 0 else ""
            if list(batch.matches(fold(x))) != list(keys.matches(fold(x))):
                raise ValueError(f"{locale} {source} {i}: changed matching forms")
            outputs = []
            tests = [
                ("scan", old_search.retrieve, keys.keys),
                ("filtered", retrieve, keys),
                ("decode and score", retrieve, batch),
            ]
            for label, fn, vocab in tests[:: 1 if i % 2 else -1]:
                cpu = process_time_ns()
                start = clock()
                extra, base = fn(x, old, winner, index, vocab, freq, docs)
                prior = promote(x, winner, extra, base)
                elapsed = clock() - start
                times[label + " cpu"].append(process_time_ns() - cpu)
                outputs.append((extra, base, prior))
                times[label].append(elapsed)
                if i in sample and source in ("litkey", "valico-silver"):
                    times[locale + " " + label].append(elapsed)
            if (
                outputs[0] != outputs[1]
                or outputs[1] != outputs[2]
                or x != ref[-1]
                or prior != ref[3]
                or old + [w for _, w in extra] != ref[5]
            ):
                raise ValueError(f"{locale} {source} {i}: changed result")
        print(locale, source, len(rows), flush=True)
    for name, v in times.items():
        print(name, len(v), summary(v), sum(v) / 1e9)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:3]))
