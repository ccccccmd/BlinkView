"""Tests for the offline performance checker. No desktop or build required."""
import unittest

from regression import measure, percentile, validate


class Measurements(unittest.TestCase):
    @staticmethod
    def rounds(values):
        return [[x] for x in values]

    def test_best_baseline_changes_with_the_metric(self):
        same = self.rounds([100] * 12)
        slow = self.rounds([130] * 12)
        mid = self.rounds([121] * 12)
        for a, b, best in [(same, slow, 'a'), (slow, same, 'b')]:
            result = measure(dict(a=a, b=b, new=mid), 'new')
            self.assertEqual((result['best'], result['verdict']), (best, 'regression'))
            self.assertEqual(measure(dict(a=a, b=b, new=same), 'new')['verdict'], 'ok')

    def test_overlapping_results_are_visible(self):
        result = measure(dict(base=self.rounds([80] * 10),
                              new=self.rounds([64, 110] * 5)), 'new')
        self.assertEqual(result['verdict'], 'watch')
        self.assertGreater(result['delta'], 0)

    def test_tail_uses_nearest_rank(self):
        self.assertEqual(percentile(list(range(1, 21)), 95), 19)
        self.assertEqual(percentile([1, 9, 2, 4], 50), 3)

    def test_incomplete_or_invalid_series(self):
        for invalid in [[3] * 4, [float('nan')] * 5, [-1] * 5]:
            with self.assertRaises(ValueError):
                measure(dict(base=self.rounds([3] * 5), new=self.rounds(invalid)), 'new')

    def test_stress_placement_is_explicit_and_cannot_be_mixed(self):
        a = dict(label='a', run='1', width='600', height='400', files='10000', steps='500')
        b = dict(a, label='b')
        args = (['a', 'b'], 1, ['stress'])
        validate([a, b], *args, desktop='offscreen')
        normal = [dict(r, desktop='isolated') for r in (a, b)]
        validate(normal, *args)
        for placement in ('isolated', 'offscreen'):
            with self.assertRaises(ValueError):
                validate([normal[0], b], *args, desktop=placement)

    def test_same_case_viewport_and_hash_required(self):
        row = dict(label='a', sample='x', sha256='hash', run='1', width='600', height='400')
        other = dict(row, label='b')
        args = (['a', 'b'], 1, {'x': 'hash'})
        validate([row, other], *args)
        for bad in [dict(width='800'), dict(sha256='other'), dict(gpu='1'),
                    dict(desktop='offscreen'), dict(label='a'), dict(run='2')]:
            with self.assertRaises(ValueError):
                validate([row, dict(other, **bad)], *args)


if __name__ == '__main__':
    unittest.main()
