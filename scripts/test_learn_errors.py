import unittest

from learn_errors import edits


class LearningTests(unittest.TestCase):
    def test_alignment_direction(self):
        for word, typo, change in [
            ("hat", "ht", ("omit", "a", "")),
            ("hat", "hart", ("insert", "", "r")),
            ("Tür", "Tur", ("replace", "ü", "u")),
            ("hat", "hta", ("swap", "at", "ta")),
        ]:
            self.assertEqual(list(edits(word, typo)), [change])
