import unittest

from domain_counts import features, terms
from domain_report import bonus, decide


class DomainRankingTests(unittest.TestCase):
    def test_exclude_whole_document_per_typo(self):
        rows = [["en_US", "fresh", 1, 0, 1, w, ["type"]] for w in ("typo", "other")]
        contexts = {("github", r[5]): ("the", "is") for r in rows}
        docs = [
            ("github", [["Typo", "typo"], ["the", "type", "is"]]),
            ("github", [["the", "type", "is"]]),
            ("de_DE", [["the", "type", "is"]]),
        ]
        self.assertEqual(
            [row[-1] for row in features(rows, contexts, docs)],
            [[[1, 1, 1]], [[2, 2, 2]]],
        )

    def test_boundaries(self):
        self.assertEqual(
            list(terms([["A", ",", "B"], ["C", "D"]])), ["a", "b", "c", "d", "c d"]
        )

    def test_frequency_cap(self):
        self.assertEqual(bonus((1023, 0, 0), 0, True), 0.8)
        self.assertEqual(bonus((1023, 0, 0), 0, False), 4)

    def test_promotion_requires_gain_and_margin(self):
        zeros = [0, 0]

        def winner(evidence, neighbors=None, previous=0):
            return decide(
                [0, 1], previous, zeros, zeros, zeros, zeros, evidence, neighbors
            )

        self.assertEqual(winner([0, 0]), 0)
        self.assertEqual(winner([0, 1]), 0)
        self.assertEqual(winner([0, 2], [1, 1]), 0)
        self.assertEqual(winner([0, 2], [0, 1]), 1)
        self.assertEqual(winner([0, 2], previous=-1), -1)
