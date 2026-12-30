import unittest
from collections import Counter

from catalog_study import (
    additions,
    features,
    inverses,
    metrics,
    nearby,
    order,
    signatures,
    units,
)
from flores_samples import samples


class CatalogStudy(unittest.TestCase):
    def test_inverse_operations(self):
        self.assertIn(("한국어", 1), inverses("한어국"))
        self.assertIn(("봇을", 2), inverses("봇봇을"))
        self.assertEqual(units("कि"), ("कि",))
        self.assertTrue(nearby("किa", "aकि"))
        self.assertTrue(nearby("bake", "baker"))
        self.assertTrue(nearby("lake", "bake"))
        self.assertFalse(nearby("basic", "basisx"))
        self.assertFalse(nearby("abc", "cab"))
        self.assertTrue(set(signatures("lost")) & set(signatures("lots")))

    def test_reversal_weight_and_hidden_target(self):
        row = ["bookk", "book", "", "", "Complete", "brook", "book"]
        items = features(row, [], Counter(), Counter(), Counter())
        row[1] = "unrelated"
        self.assertEqual(items, features(row, [], Counter(), Counter(), Counter()))
        self.assertEqual(order(items, (0, 0, 0, 0))[0], "brook")
        self.assertEqual(order(items, (0, 0, 0, 3))[0], "book")

    def test_candidate_filter(self):
        row = ["boke", "", "", "", "", "bike"]
        candidates = {"boke": {"bike", "bake", "bore", "boke"}}
        self.assertEqual(
            additions(row, candidates, {"bike", "bake", "bore"}, Counter(bore=2)),
            ["bore", "bake"],
        )
        self.assertEqual(metrics([("x", []), ("x", ["a", "b", "x"])]), [0, 1, 1, 1])

    def test_exclude_both_sides_across_splits(self):
        excluded = {"example"}
        lines = ["example each string appears once within these words"]
        test = list(samples("en_US", lines, excluded, "devtest"))
        self.assertTrue(test)
        self.assertFalse(list(samples("en_US", lines, excluded, "dev")))
        values = [word.casefold() for row in test for word in row[:2]]
        self.assertNotIn("example", values)
        self.assertEqual(len(values), len(set(values)))
