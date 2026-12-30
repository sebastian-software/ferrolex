import unittest

from choice_challenger import shape
from choice_report import promote


class DecisionTests(unittest.TestCase):
    def pick(self, typo, words, lead, protected=False):
        return promote(
            typo, words, [0, 1], [0, 0], [0, 0], [0, lead], [0, 0], 0, protected
        )

    def test_require_margin(self):
        self.assertEqual(self.pick("fot", ["fit", "foot"], 0.79), 0)
        self.assertEqual(self.pick("fot", ["fit", "foot"], 0.81), 1)

    def test_keep_existing_corrections(self):
        self.assertEqual(self.pick("thier", ["their", "thief"], 10), 0)
        self.assertEqual(self.pick("worrd", ["word", "ward"], 10), 0)
        self.assertEqual(self.pick("citta", ["città", "cita"], 10), 0)
        self.assertEqual(self.pick("actual", ["atual", "factual"], 10, True), 0)

    def test_empty_list(self):
        self.assertEqual(promote("x", [], [], [], [], [], [], -1, False), -1)

    def test_shape_collapses_runs(self):
        self.assertEqual(shape("letter"), "leter")
        self.assertEqual(shape(""), "")
