import json
import unittest
from importlib.util import find_spec

from external_reserve import aligned, collect, eligible, reserve


class ReserveTests(unittest.TestCase):
    def test_alignment(self):
        words, pairs = aligned(["eins\teins", "^\t", "zwie\tzwei"])
        self.assertEqual(words, ["eins", "zwie"])
        self.assertIn(["zwie", "zwei"], pairs)

    def test_audit_and_blocking(self):
        lines = [
            json.dumps({"typo": str(i), "target": "word", "document": str(i)})
            for i in range(25)
        ]
        self.assertEqual(list(reserve(lines, set())), [])
        lines = [
            json.dumps({"typo": str(i), "target": str(i), "document": None})
            for i in range(25)
        ]
        held = list(reserve(lines, set()))
        self.assertEqual(len(held), 7)
        self.assertEqual(list(reserve(lines, {str(i) for i in range(25)})), [])

    @unittest.skipUnless(find_spec("rapidfuzz"), "requires RapidFuzz")
    def test_filters_and_context(self):
        for x, y in [
            ("CIAO", "ciao"),
            ("Wort", "wort"),
            ("ciaooo", "ciao"),
            ("abc", "def"),
            ("foo", "foo bar"),
        ]:
            self.assertFalse(eligible(x, y))
        rows = [
            ("example", "it_IT", ["a", "b", "c", "qesto", "d"], [("qesto", "questo")])
        ]
        self.assertFalse(collect(rows, {"questo"}))
        item = collect(rows, set())["example", "it_IT", "qesto"]["questo"]
        self.assertEqual(item[-2:], (["b", "c"], ["d"]))
