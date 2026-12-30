import unittest
from collections import Counter
from importlib.util import find_spec

from form_candidates import index_docs, promote, retrieve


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
            "tast", ["test"], "test", {w: [w] for w in vocab}, vocab, Counter(), docs
        )
        self.assertEqual([w for _, w in items], ["taste"])

    def test_secondary_pool_bound_and_ties(self):
        vocab = ["form" + c for c in "abcdefghijklmnop"]
        items, _ = retrieve(
            "form",
            [],
            "",
            {w: [w] for w in vocab},
            vocab[::-1],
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
