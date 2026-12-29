import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from catalog_models import qualifies
from catalog_samples import mutate, prepare


class CatalogTests(unittest.TestCase):
    def test_require_evidence_in_every_region(self):
        clean = (100, 70, 75, 90, 90)
        suites = dict(test=clean, synthetic=clean, office=clean)
        self.assertTrue(qualifies({"pt_BR": suites}))
        for result in (None, (99, 70, 75, 90, 90), (100, 70, 70, 90, 90),
                       (100, 70, 75, 90, 89)):
            self.assertFalse(qualifies({"pt_BR": suites, "pt_PT": dict(suites, office=result)}))
        self.assertFalse(qualifies({"pl_PL": dict(suites, test=(3, 3, 2, 3, 3))}))

    def test_exclude_both_regions_and_both_sides(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            for locale, line in [("pt_BR", "palavra\tcorreto"), ("pt_PT", "outra\terrado")]:
                path = root / "languages" / locale / "tests"
                path.mkdir(parents=True)
                (path / "typos.tsv").write_text(line, encoding="utf-8")
            (root / "frequencies").mkdir()
            (root / "frequencies/pt.freq.tsv").write_text(
                "palavra\t2\ncorreto\t3\noutra\t4\nerrado\t5\ncasa\t6\n", encoding="utf-8")
            prepare(root, root / "out")
            for locale in ("pt_BR", "pt_PT"):
                sample = (root / "out" / f"{locale}.train").read_text(encoding="utf-8")
                self.assertEqual(sample, f"{locale}\t{mutate(locale, 'casa')}\tcasa\n")

    def test_keep_marks_with_their_base(self):
        for word in ("किकिकि", "কিকিকি"):
            result = mutate("hi_IN", word)
            self.assertIn(result, (word[:2] * n for n in (2, 3, 4)))
