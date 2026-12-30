import unittest
from collections import Counter

from core_features import Evidence, close, initials, keys
from core_github import single
from core_ranking import TRAIN
from core_report import report


class CoreTests(unittest.TestCase):
    def test_only_single_word_edits(self):
        before = "Here is an exampel in this very long sentence."
        after = before.replace("exampel", "example")
        self.assertEqual(single(before, after), ("exampel", "example"))
        self.assertIsNone(single(before, after.replace("very", "quite")))
        self.assertIsNone(single(before + " = x", after + " = x"))
        self.assertIsNone(single("exampel", "example"))

    def test_missing_initial(self):
        forms = set(initials("anuary", {"january"}, ["j"], Counter()))
        self.assertIn("January", forms)
        self.assertIn("One", initials("Oe", set(), ["n"], Counter(one=4)))
        self.assertNotIn("Aoe", initials("oe", set(), ["a"], Counter()))

    def test_layouts(self):
        self.assertTrue(close(keys("de"), "z", "u"))
        self.assertFalse(close(keys("en"), "z", "u"))
        self.assertTrue(close(keys("ru"), "ы", "в"))
        self.assertTrue(close(keys("fr"), "a", "z"))
        self.assertFalse(close(keys("fr"), "", "z"))

    def test_compound_and_stem(self):
        evidence = Evidence("de", Counter(haus=12, boot=7, boote=3, booten=2))
        self.assertGreater(evidence("hausbot", "Hausboot")[3], 0)
        self.assertGreater(evidence("bootee", "Boote")[2], 0)

    def test_held_out_sources(self):
        self.assertTrue(TRAIN.isdisjoint({"github", "learner", "merlin", "devtest"}))
        with self.assertRaises(ValueError):
            report(["de_DE cases 1 1 1"])
