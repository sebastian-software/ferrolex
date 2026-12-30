import unittest

from catalog_transfer import partitions, scores, validate
from catalog_vectors import forms, neighbors, restore, vietnamese_key


class TransferTests(unittest.TestCase):
    def test_incomplete_export(self):
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            validate({"en_US": 0}, [])

    def test_group_variants(self):
        folds = partitions(
            [
                "en_US",
                "ar",
                "de_DE",
                "de_CH",
                "de_AT",
                "en_GB",
                "fr_FR",
                "it_IT",
                "ko_KR",
            ]
        )
        self.assertEqual(len(set(folds.values())), 5)
        self.assertEqual(folds["de_AT"], folds["de_CH"])
        self.assertEqual(folds["de_DE"], folds["de_CH"])
        self.assertEqual(folds["en_US"], folds["en_GB"])

    def test_missing_and_cutoffs(self):
        self.assertEqual(scores(-1), [0, 0, 0, 0])
        self.assertEqual(scores(0), [1, 1, 1, 1])
        self.assertEqual(scores(3), [0, 0, 1, 1])
        self.assertEqual(scores(10), [0, 0, 0, 1])

    def test_missing_unit(self):
        self.assertEqual(list(forms("कि", ["र"])), ["रकि", "किर"])
        self.assertIn("설치되어", restore("설되어", neighbors(["설치되는"]), {}))
        self.assertIn("sõna", restore("sona", {}, {"o": {"õ"}}))

    def test_vietnamese(self):
        self.assertEqual(vietnamese_key("suống"), vietnamese_key("xuống"))
        self.assertEqual(vietnamese_key("ngở"), vietnamese_key("ngỡ"))
        self.assertNotEqual(vietnamese_key("ma"), vietnamese_key("má"))
