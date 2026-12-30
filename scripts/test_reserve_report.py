import unittest
from importlib.util import find_spec

from domain_counts import source
from reserve_report import compare, intervals


class ReserveTests(unittest.TestCase):
    def test_overlap_in_either_direction(self):
        for x, y in [("STRASSE", "new"), ("new", "test")]:
            with self.assertRaisesRegex(ValueError, "MERLIN overlap"):
                compare(
                    [("de", "merlin", "Straße", "Test")] * 2084,
                    [("de", "sample", y, x)],
                )

    def test_training_size(self):
        with self.assertRaisesRegex(ValueError, "Incomplete MERLIN"):
            compare([], [])

    def test_context_enabled(self):
        self.assertEqual(source("it_IT", "external"), "it_IT")
        self.assertEqual(source("de_DE", "external"), "de_DE")

    @unittest.skipUnless(find_spec("numpy"), "requires study dependencies")
    def test_resample_targets_together(self):
        rows = []
        for i in range(30):
            goal = f"goal{i}"
            rows.append(("de", "sample", goal, "wrong", 1, ["wrong", goal], [0, 3]))
            rows.append(("de", "sample", goal, goal, 1, ["wrong", goal], [3, 0]))
        self.assertEqual(intervals(rows), "+0.00 to +0.00")
        self.assertEqual(intervals(rows[:2] * 40), "—")
