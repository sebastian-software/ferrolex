import unittest

from form_ranking import choose, folds, measure


class RankingTests(unittest.TestCase):
    def test_group_transitive_overlaps_and_case_variants(self):
        rows = [
            ("de", "a", "Straße", "x"),
            ("de", "b", "Y", "STRASSE"),
            ("it", "c", "z", "y"),
            ("it", "d", "other", "word"),
        ]
        groups = folds(rows)
        self.assertEqual(len(set(groups[:3])), 1)
        self.assertEqual(folds(rows[::-1]), groups[::-1])

    def test_exact_margin_keeps_winner(self):
        self.assertEqual(choose("b", ["a", "b"], [3, 1]), "b")
        self.assertEqual(choose("b", ["a", "b"], [3.1, 1]), "a")
        self.assertEqual(choose("", [], []), "")

    def test_count_recovered_first_hits_separately(self):
        rows = [
            ("de", "test", "c", "a", 1, ["a", "b", "c"], [0, 1, 3]),
            ("de", "test", "b", "b", 1, ["a", "b"], [3, 0]),
            ("de", "test", "x", "a", 1, ["a", "b"], [0, 3]),
        ]
        stats = measure(rows)["de", "test"]
        self.assertEqual((stats["prior_extra"], stats["current_extra"]), (1, 1))
        self.assertEqual((stats["won"], stats["lost"], stats["changed"]), (1, 1, 3))
