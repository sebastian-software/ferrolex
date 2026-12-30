import unittest

from wiki_inputs import changes, tokens
from wiki_report import validate


class ExternalTests(unittest.TestCase):
    def test_isolated_changes(self):
        self.assertEqual(
            list(
                changes(
                    tokens("Die Blume blüt. Sie ist rot."),
                    tokens("Die Blume blüht. Sie ist rosa."),
                )
            ),
            [("blüt", "blüht"), ("rot", "rosa")],
        )

    def test_reject_case_only_and_adjacent_edits(self):
        self.assertEqual(
            list(changes(tokens("ciao, qui sta."), tokens("Ciao, lui vive."))), []
        )

    def test_normalization(self):
        self.assertEqual(tokens("caffe\u0300!"), ["caffè", "!"])

    def test_reject_cross_side_overlap(self):
        with self.assertRaisesRegex(ValueError, "MERLIN overlap"):
            validate([("de", "a", "Straße", "x")] * 2084, [("de", "b", "z", "STRASSE")])
