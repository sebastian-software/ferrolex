import unittest
from tempfile import TemporaryDirectory
from pathlib import Path

from learn_errors import Case, edits, evaluate, features, fit, fold, read, scores, train
from augment_errors import mutate


class LearningTests(unittest.TestCase):
    def test_context_is_case_insensitive_and_counts_only_vowel_replacements(self):
        context = features("tur", "Tür", 0, 5, 4)[2]
        self.assertEqual(context["prefix"], 1 / 3)
        self.assertEqual(context["suffix"], 1 / 3)
        self.assertEqual(context["vowels"], 1)
        self.assertEqual(features("tur", "Tuch", 0, 5, 8)[2]["vowels"], 0)

    def test_repeated_key_prior_only_affects_german_v2_inference(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "cases.tsv"
            path.write_text("".join(
                f"{locale}\ttüür\tTür\tTor\t5\t4\tTür\t5\t4\n"
                for locale in ("en_US", "de_DE", "de_AT")), encoding="utf-8")
            for locale, (case,) in read(path).items():
                self.assertEqual(scores(case, {}, 2), [0, 0 if locale == "en_US" else 1.5])
                self.assertEqual(scores(case, {}, 2, training=True), [0, 0])
                self.assertEqual(scores(case, {}, 1), [0, 0])

    def test_augmentation_is_confined_to_training_targets(self):
        def sample(target):
            return Case("cet", target, 0, [
                features("cet", word, i, 5, 8) for i, word in enumerate((target, "cut"))
            ])

        training = [sample("cat")]
        self.assertEqual(fit(training, 2, [sample("cot")]), fit(training, 2, []))
        self.assertNotEqual(fit(training, 2, [sample("CAT")]), fit(training, 2, []))
        for word in ("text", "sample", "testing"):
            lengths = [len(mutate("en_US", word, second)) for second in (False, True)]
            self.assertEqual(lengths.count(len(word)), 1)

    def test_wide_exports_do_not_change_training(self):
        words = [features("cet", "cat", i, 5, 8) for i in range(24)]
        wide = Case("cet", "cat", 0, words)
        for mode in (1, 2):
            self.assertEqual(train([wide], mode),
                             train([wide._replace(candidates=words[:10])], mode))
            self.assertFalse(train([wide._replace(correct=10)], mode))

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
