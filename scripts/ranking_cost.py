"""Warm per-query cost of #422 on the frozen #426 candidate pools."""

import gc
import json
import pickle
import sys
import tracemalloc
from collections import defaultdict
from hashlib import sha256
from pathlib import Path
from time import perf_counter_ns as clock

import numpy as np
import psutil
from catalog_study import counts
from form_candidates import evaluate, index_docs, promote, retrieve, search_index
from form_ranking import choose, fit_ranker, prepare, vector
from inflection_report import rank_rows
from reserve_inputs import load_cases
from reserve_report import split


def summary(samples):
    return [round(float(x) / 1000, 2) for x in np.percentile(samples, [50, 95, 99])]


def memory(model):
    # Only deserialize the bytes generated in this process.
    blob = pickle.dumps(model, protocol=5)
    gc.collect()
    tracemalloc.start()
    copy = pickle.loads(blob)
    live, peak = tracemalloc.get_traced_memory()
    tracemalloc.stop()
    print("model bytes (serialized, live, peak)", len(blob), live, peak, flush=True)
    return copy


def rerank(model, row, docs, freq, pairs):
    _, _, _, prior, _, words, _, x = row
    features = [vector(x, w, docs, freq, pairs) for w in words]
    mid = clock()
    scores = model.decision_function(features)
    return choose(prior, words, scores), mid


def resident(root, tables, locale, source, blob):
    # The earlier classifiers already require sklearn in the Python process.
    from sklearn.ensemble import HistGradientBoostingClassifier

    process = psutil.Process()
    folder = root / "reserve-run"

    def rss():
        gc.collect()
        return process.memory_info().rss

    base = rss()
    start = clock()
    model = pickle.loads(blob)
    loaded = clock()
    if not isinstance(model, HistGradientBoostingClassifier):
        raise TypeError("Unexpected estimator")
    example = [0.0] * model.n_features_in_
    model.decision_function([example] * 24)
    warm = clock()
    model_rss = rss()
    wanted = {
        x
        for (lang, x), r in load_cases(root).items()
        if lang == locale and r["source"] == source
    }
    with (folder / f"{source}-{locale}.jsonl").open() as stream:
        docs = index_docs(([doc] for doc in map(json.loads, stream)), wanted)
    freq, pairs = counts(root, tables, locale[:2])
    valid = set((folder / f"{locale}.valid").read_text().splitlines())
    index, keys = search_index(root, locale, freq, docs, valid)
    del valid
    # Retain all shared structures until after the final snapshot.
    print(
        locale,
        "RSS bytes (base, warm model, with search)",
        base,
        model_rss,
        rss(),
        "load and first call us",
        (loaded - start) / 1000,
        (warm - loaded) / 1000,
        "pairs, index and key counts",
        len(pairs),
        len(index),
        len(keys),
        flush=True,
    )


def snapshots(root, tables, model):
    import multiprocessing

    context = multiprocessing.get_context("spawn")
    for locale, source in (("de_DE", "litkey"), ("it_IT", "valico-silver")):
        process = context.Process(
            target=resident,
            args=(root, tables, locale, source, pickle.dumps(model, protocol=5)),
        )
        process.start()
        process.join()
        if process.exitcode:
            raise RuntimeError("RSS measurement failed")


def train_model(training):
    if len(training) != 2084:
        raise ValueError("Incomplete training data")
    train = [
        (v, w == goal)
        for _, _, goal, _, _, words, features, _ in training
        for v, w in zip(features, words, strict=True)
    ]
    return fit_ranker(train)


def run(root, tables, training):
    model = memory(train_model(training))
    groups, _ = split(root)
    folder = root / "reserve-run"
    times = defaultdict(list)
    batch = []
    checks = 0
    hits = 0
    for (locale, source), group in sorted(groups.items()):

        def documents(_root, src=source, lang=locale):
            if src != "dyslist":
                with (folder / f"{src}-{lang}.jsonl").open() as stream:
                    for doc in map(json.loads, stream):
                        yield lang, [doc]

        rows = json.loads((folder / f"{source}-{locale}.features").read_text())
        if [(r[-1], r[2]) for r in rows] != [(r[5], y) for r, y in group]:
            raise ValueError("Mismatched reserve")
        docs = index_docs((seq for _, seq in documents(root)), {r[-1] for r in rows})
        freq, pairs = counts(root, tables, locale[:2])
        cached = [v for r in rows for v in r[6]]
        scores = model.decision_function(cached)
        expected = []
        pos = 0
        for row in rows:
            words = row[5]
            expected.append(choose(row[3], words, scores[pos : pos + len(words)]))
            pos += len(words)
        for row in rows[:12]:
            rerank(model, row, docs, freq, pairs)
        for run_id in range(3):
            start = clock()
            model.decision_function(cached)
            batch.append((clock() - start, len(rows)))
            for i in range(len(rows)) if run_id != 1 else reversed(range(len(rows))):
                start = clock()
                result, mid = rerank(model, rows[i], docs, freq, pairs)
                end = clock()
                if result != expected[i]:
                    raise ValueError("Batch and single disagree")
                times["features"].append(mid - start)
                times["inference"].append(end - mid)
                times["increment"].append(end - start)
                times[locale].append(end - start)
        checks += len(rows)
        hits += sum(w == r[2] for w, r in zip(expected, rows))
        print(locale, source, len(rows), flush=True)
        if source in ("litkey", "valico-silver"):
            sample = sorted(
                range(len(rows)), key=lambda i: sha256(rows[i][-1].encode()).digest()
            )[:128]
            original = list(rank_rows(root, tables, [r for r, _ in group], documents))
            valid = set((folder / f"{locale}.valid").read_text().splitlines())
            index, keys = search_index(root, locale, freq, docs, valid)
            for i in sample:
                _, _, x, old, _, _, _, current, *_ = original[i]
                winner = old[current] if current >= 0 else ""
                start = clock()
                extra, base = retrieve(x, old, winner, index, keys, freq, docs)
                prior = promote(x, winner, extra, base)
                mid = clock()
                result, _ = rerank(model, rows[i], docs, freq, pairs)
                end = clock()
                if (
                    prior != rows[i][3]
                    or old + [w for _, w in extra] != rows[i][5]
                    or result != expected[i]
                ):
                    raise ValueError("Changed retrieval")
                times[locale + " search"].append(mid - start)
                times[locale + " combined"].append(end - start)
            del index, keys, valid
            peaks = []
            tracemalloc.start()
            for i in sample:
                before = tracemalloc.get_traced_memory()[0]
                tracemalloc.reset_peak()
                rerank(model, rows[i], docs, freq, pairs)
                peaks.append(tracemalloc.get_traced_memory()[1] - before)
            tracemalloc.stop()
            print(
                locale,
                "working bytes p50 p95 max",
                np.percentile(peaks, [50, 95, 100]),
                flush=True,
            )
    print("pairs, first hits", checks, hits)
    for name, values in times.items():
        print(name, len(values), summary(values))
    print(
        "batched inference us per query",
        sum(t for t, _ in batch) / sum(n for _, n in batch) / 1000,
    )
    if (checks, hits) != (5818, 4224):
        raise ValueError("Changed reserve totals")
    snapshots(root, tables, model)


if __name__ == "__main__":
    root, tables = map(Path, sys.argv[1:3])
    training = list(prepare(root, tables, list(evaluate(root, tables))))
    run(root, tables, training)
