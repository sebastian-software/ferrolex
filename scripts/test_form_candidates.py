import unittest
from collections import Counter
from importlib.util import find_spec
from pathlib import Path

from form_candidates import index_docs, promote, retrieve
from form_index import FormIndex, NativeBatch


class FormTests(unittest.TestCase):
    def test_document_exclusion_and_ambiguous_neighbors(self):
        docs = [[["My", "typo"], ["target"]], [["Another", "typo"]], [["target"]]]
        counts, excluded, contexts = index_docs(docs, {"typo"})
        self.assertNotIn("typo", contexts)
        self.assertEqual(
            counts["target"] - sum(d["target"] for d in excluded["typo"]), 1
        )


@unittest.skipUnless(
    find_spec("rapidfuzz"), "requires the study's RapidFuzz dependency"
)
class RetrievalTests(unittest.TestCase):
    def test_exclude_typo_document_and_existing_candidates(self):
        docs = index_docs([[["tast", "task"]], [["test", "taste"]]], {"tast"})
        vocab = ["tast", "task", "test", "taste"]
        items, _ = retrieve(
            "tast",
            ["test"],
            "test",
            {w: [w] for w in vocab},
            FormIndex(vocab),
            Counter(),
            docs,
        )
        self.assertEqual([w for _, w in items], ["taste"])

    def test_secondary_pool_bound_and_ties(self):
        vocab = ["form" + c for c in "abcdefghijklmnop"]
        items, _ = retrieve(
            "form",
            [],
            "",
            {w: [w] for w in vocab},
            FormIndex(vocab[::-1]),
            Counter(vocab),
            index_docs([], {"form"}),
        )
        self.assertEqual([w for _, w in items], vocab[:12])

    def test_keep_marks_in_prefix(self):
        self.assertEqual(promote("füle", "fülle", [(20, "fuge")], 0), "fülle")

    def test_strict_margin_and_empty_lists(self):
        self.assertEqual(promote("tast", "test", [], 0), "test")
        self.assertEqual(promote("tast", "", [(0, "taste")], 0), "taste")
        self.assertEqual(promote("tast", "test", [(3, "taste")], 0), "test")
        self.assertEqual(promote("tast", "test", [(4, "taste")], 0), "taste")
        self.assertEqual(promote("tast", "test", [(4, "taster")], 0), "test")


class IndexTests(unittest.TestCase):
    @unittest.skipUnless(
        find_spec("rapidfuzz")
        and Path("target/release/examples/form_search").is_file(),
        "build the form_search example and install RapidFuzz",
    )
    def test_native_batch_matches_full_scan(self):
        from itertools import product

        from rapidfuzz.distance import Levenshtein

        keys = ["".join(chars) for n in range(6) for chars in product("aß猫", repeat=n)]
        keys.extend(["", "aß", "猫猫猫猫猫猫", "aß猫aß猫aß"])
        queries = [*keys, "unrelated"]
        batch = NativeBatch(keys, queries)
        for query in queries:
            radius = min(4, max(2, len(query) // 2))
            expected = [
                (key, d)
                for key in keys
                if (d := Levenshtein.distance(query, key)) <= radius
            ]
            self.assertEqual(list(batch.matches(query)), expected)

    def test_duplicates_and_block_boundaries(self):
        keys = ["xyz"] * 255 + ["abb", "bba", "bbb", "aab"]
        self.assertEqual(list(FormIndex(keys).candidates("abb", 0)), ["abb", "bba"])
        self.assertEqual(list(FormIndex(keys).candidates("abb", 1)), keys[255:])

    def test_length_penalty(self):
        index = FormIndex(["", "a", "ax", "abx", "abxy", "axyz", "abaa"])
        self.assertEqual(list(index.candidates("ab", 1)), ["a", "ax", "abx"])
        self.assertEqual(list(index.candidates("", 1)), ["", "a"])

    @unittest.skipUnless(find_spec("rapidfuzz"), "requires RapidFuzz")
    def test_no_valid_edit_pruned(self):
        from itertools import product

        from rapidfuzz.distance import Levenshtein

        keys = ["".join(chars) for n in range(6) for chars in product("aß猫", repeat=n)]
        index = FormIndex(keys)
        for query in keys:
            distances = [Levenshtein.distance(query, w) for w in keys]
            for radius in range(5):
                allowed = set(index.candidates(query, radius))
                self.assertTrue(
                    all(w in allowed for w, d in zip(keys, distances) if d <= radius)
                )
