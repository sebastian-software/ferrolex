import unittest

from learn_errors import Case, edits, evaluate, features, fold, train


class LearningTests(unittest.TestCase):
    def test_alignment_direction(self):
        for word, typo, change in [
            ("hat", "ht", ("omit", "a", "")),
            ("hat", "hart", ("insert", "", "r")),
            ("Tür", "Tur", ("replace", "ü", "u")),
            ("hat", "hta", ("swap", "at", "ta")),
        ]:
            self.assertEqual(list(edits(word, typo)), [change])

    def test_group_by_casefolded_target(self):
        self.assertEqual(fold("Straße"), fold("STRASSE"))

    def test_missing_targets_are_misses_and_never_train(self):
        empty = Case("abc", "xyz", -1, [])
        missing = Case("ab", "abc", -1, [features("ab", "ad", 0, 5, 8)])
        self.assertFalse(train([empty, missing], 1))
        self.assertFalse(any(evaluate([], [empty, missing]).values()))

    def test_learned_confusion_transfers_to_another_word(self):
        def case(prefix):
            typo = prefix + "u"
            words = [prefix + "o", prefix + "ü"]
            return Case(typo, words[1], 1, [
                features(typo, word, i, 5, 8) for i, word in enumerate(words)
            ])

        training = [case("t")]
        weights = train(training, 1)
        self.assertGreater(weights["replace", "ü", "u"], 0)
        self.assertEqual(evaluate(training, [case("m")])[1, "wins"], 1)


if __name__ == "__main__":
    unittest.main()
