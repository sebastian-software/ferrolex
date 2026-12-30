import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from domain_counts import source
from domain_report import bonus
from inflection_report import samples, weighted


class InflectionTests(unittest.TestCase):
    def test_prior_weights_match(self):
        for item in [(0, 0, 0), (7, 1, 2), (1024, 23, 10)]:
            self.assertAlmostEqual(weighted(item, 0.4, 2), bonus(item, 0, False))

    def test_grid_never_reads_test_file(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "core").mkdir()
            (root / "core/choice-models.jsonl").write_text(
                '["de_DE","learner"]\n["en_US","github"]\n'
            )
            self.assertEqual(list(samples(root, grid=True)), [["de_DE", "learner"]])

    def test_language_specific_source(self):
        self.assertEqual(source("it_IT", "inflection"), "it_IT")
        self.assertEqual(source("de_DE", "inflection"), "de_DE")
        self.assertEqual(source("en_US", "inflection"), "")
