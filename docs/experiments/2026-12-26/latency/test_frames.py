import unittest
from frames import summarize, percentile


class FrameTests(unittest.TestCase):
    def test_repeated_missing_and_independent_frames(self):
        pc = [(t, i, t-3, t-2, a, b, 0, 0) for i, (t, a, b) in enumerate([
            (99, 1, 1), (100, 1, 2), (101, 2, 3), (102, 3, 3),
            (103, 0, 3), (1000100, 4, 0), (2000100, 5, 5)])]
        # Missing phone callback at 101 must not count as a display.
        phone = {t: (t+5, t+110, t+115, t+120, 100)
                 for t in (99, 100, 102, 103, 1000100, 2000100)}
        bins, stages = summarize(pc, phone, 100, 2)
        self.assertEqual([b[:4] for b in bins], [[4, 3, 1, 2], [1, 1, 1, 0]])
        self.assertEqual(stages[-1], [23]*4)
        self.assertEqual(sum(col[0] for col in stages[:-1]), 23)

    def test_rank_and_incomplete_trace(self):
        self.assertEqual(percentile(range(1, 21)), 19)
        self.assertIsNone(percentile([]))
        with self.assertRaises(ValueError):
            summarize([], {}, 0, 1)
        with self.assertRaises(ValueError):
            summarize([(1,)*8, (1,)*8], {}, 0, 1)


if __name__ == "__main__":
    unittest.main()
