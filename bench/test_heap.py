"""Validation of aggregate, address-free heap traces."""
import csv
from pathlib import Path
import tempfile
import unittest

from heap import CLOSED, FIELDS, combine, summarize


class HeapTraceTests(unittest.TestCase):
    def check_rows(self, ids):
        with tempfile.TemporaryDirectory() as tmp:
            trace = Path(tmp) / 'trace.csv'
            with trace.open('w', newline='', encoding='ascii') as f:
                writer = csv.writer(f)
                for number in ids:
                    writer.writerow([number] + [1] * (len(FIELDS) - 1))
            return combine(trace, [dict(id=i, gdi=1) for i in (10, 11, 12)])

    def test_complete(self):
        self.assertEqual(self.check_rows([10, 11, 12, CLOSED])['id'], CLOSED)

    def test_malformed_series(self):
        for ids in ([10, 11, 12], [10, 12, CLOSED], [10, 11, 11, 12, CLOSED],
                    [11, 10, 12, CLOSED]):
            with self.subTest(ids=ids), self.assertRaises(RuntimeError):
                self.check_rows(ids)

    def test_compare_only_matching_trim_points(self):
        base = dict.fromkeys(FIELDS, 1)
        base.update(handles=1, gdi=1, user=1)
        rows = [dict(base, phase='idle', small_bytes=99999)]
        for i in range(10):
            rows.append(dict(base, phase='trim', small_bytes=256*i))
        result = summarize('test', rows, base)
        self.assertIn('9/9 intervals', result)
        self.assertIn('512 | 1,792 | +1,280 | 0 | 2,304', result)
        self.assertNotIn('99,999', result)
