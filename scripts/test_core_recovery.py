import unittest

from score_recovery import portuguese_priority, reorder


class RecoveryTests(unittest.TestCase):
    def test_fill_only_after_existing_ranks(self):
        self.assertEqual(
            reorder("it_IT", "citta", ["a", "b", "c", "d"], 2, [1, 2, 10, 20], 2),
            [1, 0, 3, 2],
        )
        self.assertEqual(reorder("en_US", "ax", [], 0, [], 0), [])
        self.assertEqual(reorder("de_DE", "ax", ["a", "b"], 0, [1, 2], 0), [1, 0])

    def test_priority_requires_original_suggestion_and_portuguese(self):
        words = ["atual", "factual"]
        for locale, n, first in [
            ("pt_BR", 2, 0),
            ("pt_PT", 2, 0),
            ("en_US", 2, 1),
            ("pt_PT", 0, 1),
        ]:
            self.assertEqual(reorder(locale, "actual", words, 2, [0, 1], n)[0], first)

    def test_vowel_change_before_another_vowel(self):
        self.assertTrue(portuguese_priority("afear", "afiar", "afetar"))
        self.assertFalse(portuguese_priority("fomar", "fumar", "formar"))
        self.assertFalse(portuguese_priority("afear", "afiar", "atear"))
