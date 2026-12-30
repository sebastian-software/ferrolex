import unittest
from collections import Counter, defaultdict

from first_choice import relative
from first_context import collect
from first_report import choose, support, validate


class FirstChoiceTests(unittest.TestCase):
    def test_relative_features(self):
        a, b = [0] * 31, [0] * 31
        a[1], b[1] = 2, 5
        rows = relative("oct", ["cat", "cut"], [a, b], 1)
        self.assertEqual([r[-6] for r in rows], [-3, 0])
        self.assertEqual([r[30] for r in rows], [False, True])

    def test_recovery_can_win(self):
        self.assertEqual(
            choose("it_IT", "citta", ["cita", "città"], 1, [1, 0], [1, 1], 1, [0, 1]),
            (0, 1),
        )
        self.assertEqual(choose("it_IT", "x", [], 0, [], [], 0, []), (-1, -1))

    def test_priority_and_ties(self):
        self.assertEqual(
            choose(
                "pt_BR", "actual", ["atual", "factual"], 2, [0, 1], [0, 9], 2, [0, 3]
            ),
            (0, 0),
        )
        self.assertEqual(
            choose("en_US", "ab", ["ax", "as"], 2, [0, 1], [1, 0], 2, [0, 0]), (1, 1)
        )

    def test_original_neighbors(self):
        found = defaultdict(set)
        collect(["A", "bad", ",", "bad", "Test"], {"bad"}, found)
        self.assertEqual(found["bad"], {("a", ""), ("", "test")})
        self.assertGreater(
            support("Word", "a", "", Counter(), Counter({("a", "word"): 1})), 0
        )

    def test_missing_baseline(self):
        with self.assertRaises(ValueError):
            validate({("cases", "de_DE"): Counter(N=1)}, [])
