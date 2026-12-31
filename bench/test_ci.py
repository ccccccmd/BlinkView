"""Hosted benchmark checks that need neither Windows nor a GPU."""
import csv
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import ci


class HostedChecks(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.out = Path(tmp.name)
        self.meta = dict(mode='quick', arch='x64', reference='v1.2.0', revision='test',
                         binaries=dict(base='abc', candidate='abc'), zoom_runs=5,
                         samples={p: p for p in ci.PHOTOS})
        self.rows = [dict(label=label, run=i, sample=name, sha256=name, gpu=0,
                          desktop='isolated', width=900, height=600, first_ms=i, full_ms=i + 1,
                          stable_ms=i, stable_from_first=1, private_mib=5, peak_mib=10,
                          working_mib=6, settled=1)
                     for name in ci.PHOTOS for label in ci.LABELS for i in range(1, 6)]
        self.write('memory', self.rows)
        for photo in ci.PHOTOS:
            for suffix in ('zoom', 'memory'):
                self.write(photo + '-' + suffix, [r for r in self.rows if r['sample'] == photo])

    def write(self, name, rows):
        with (self.out / (name + '.csv')).open('w', newline='', encoding='utf8') as f:
            writer = csv.DictWriter(f, fieldnames=list(rows[0]))
            writer.writeheader()
            writer.writerows(rows)

    def test_identity_and_first_paint_counts(self):
        text = ci.report(self.out, self.meta)
        self.assertIn('v1.2.0 → test', text)
        self.assertIn('Identical executables', text)
        self.assertIn('5/5 | 5/5', text)
        self.assertIn('first_ms | 3.000 | 3.000', text)
        self.assertNotIn('P95', text)

    def test_jpeg_report_uses_the_separate_startup_pass(self):
        self.meta['mode'] = 'jpeg'
        rows = [dict(r, run=r['run'] + n * 5, first_ms=n + 10, full_ms=n + 15, settled=0)
                for n in range(5) for r in self.rows]
        self.write('startup', rows)
        text = ci.report(self.out, self.meta)
        self.assertIn('first_ms P95 | 14.000 | 14.000', text)
        self.assertIn('private_mib | 5.000 | 5.000', text)
        rows[0]['settled'] = 1
        self.write('startup', rows)
        with self.assertRaises(ValueError):
            ci.report(self.out, self.meta)

    def test_checks_zoom_against_startup(self):
        rows = [r for r in self.rows if r['sample'] == ci.PHOTOS[0]]
        for field, value in [('width', 901), ('sha256', 'changed'), ('stable_ms', 0)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.write(ci.PHOTOS[0] + '-zoom', [dict(r, **{field: value}) for r in rows])
                ci.report(self.out, self.meta)

    def test_fail_on_incomplete_settled_data(self):
        self.write('memory', self.rows[:-1])
        with self.assertRaises(ValueError):
            ci.report(self.out, self.meta)

    def test_detail_paint_needs_paired_events_and_process_peaks(self):
        photo = 'dense-progressive.jpg'
        self.meta.update(detail_samples={photo: 'bytes'}, detail_runs=5)
        rows = [dict(r, sample=photo, sha256='bytes', detail_ms=601, openpeak_mib=9)
                for r in self.rows if r['sample'] == ci.PHOTOS[0]]
        self.write('detail', rows)
        self.assertIn('detail_ms | 601.000 | 601.000', ci.report(self.out, self.meta))
        for bad in [rows[:-1], [dict(r, detail_ms=0) for r in rows],
                    [dict(r, peak_mib=8) for r in rows]]:
            self.write('detail', bad)
            with self.assertRaises(ValueError):
                ci.report(self.out, self.meta)

    def test_keyboard_requires_all_rounds(self):
        rows = [dict(label=k, sample=s, round=i, first_ms=5, desktop='isolated', gpu='0')
                for k in ci.LABELS for s in ci.KEYS for i in range(1, 5)
                for _ in range(1 if s in ('reader', 'next') else 8)]
        self.assertEqual(ci.keyboard(rows)['rotate']['base'], 5)
        with self.assertRaises(ValueError):
            ci.keyboard(rows[1:])
