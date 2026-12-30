"""Lossless character-count filter for the second spelling search."""

from collections import Counter


class FormIndex:
    def __init__(self, keys):
        self.keys = list(keys)
        lengths = {}
        occurrences = {}

        def mark(mapping, token, i):
            bits = mapping.setdefault(token, bytearray())
            offset = i // 8
            if len(bits) <= offset:
                bits.extend(bytes(offset + 1 - len(bits)))
            bits[offset] |= 1 << (i % 8)

        for i, key in enumerate(self.keys):
            mark(lengths, len(key), i)
            for char, n in Counter(key).items():
                for j in range(n):
                    mark(occurrences, (char, j), i)
        self.lengths = {k: int.from_bytes(v, "little") for k, v in lengths.items()}
        self.occurrences = {
            k: int.from_bytes(v, "little") for k, v in occurrences.items()
        }

    def __len__(self):
        return len(self.keys)

    def candidates(self, key, limit):
        # Each edit can remove at most one unmatched character on either side.
        # A longer candidate needs correspondingly fewer misses on the query side.
        n = len(key)
        masks = [0] * (limit + 1)
        for size in range(max(0, n - limit), n + limit + 1):
            masks[max(0, size - n)] |= self.lengths.get(size, 0)
        for j in range(1, len(masks)):
            masks[j] |= masks[j - 1]
        # Bit i in masks[j] survives with at most j misses, including the
        # length surcharge. Descend so each occurrence is used only once.
        for char, count in Counter(key).items():
            for occurrence in range(count):
                present = self.occurrences.get((char, occurrence), 0)
                for j in range(limit, 0, -1):
                    masks[j] = (masks[j] & present) | masks[j - 1]
                masks[0] &= present
        bits = masks[-1]
        packed = bits.to_bytes((bits.bit_length() + 7) // 8, "little")
        # Clear low bits in small blocks to avoid copying the full integer per hit.
        for start in range(0, len(packed), 32):
            block = int.from_bytes(packed[start : start + 32], "little")
            while block:
                yield self.keys[start * 8 + (block & -block).bit_length() - 1]
                block &= block - 1
