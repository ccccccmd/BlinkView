"""Recheck one complete Windows run without starting any viewer processes."""
import argparse
import csv
import json
import math
from pathlib import Path
import random
from statistics import median
import sys

ACTIONS = ('first-next', 'first-width', 'zoom-jpeg', 'zoom-png', 'zoom-burst', 'scroll')
BOOTSTRAPS = 1000


def percentile(values, q):
    if q == 50:
        return median(values)
    return sorted(values)[math.ceil(q * len(values) / 100) - 1]


def measure(series, candidate, q=50):
    """Compare with the lowest baseline, resampling complete paired rounds."""
    labels = list(series)
    sizes = {tuple(map(len, blocks)) for blocks in series.values()}
    if len(sizes) != 1 or not sizes or len(series[candidate]) < 5 or 0 in next(iter(sizes)):
        raise ValueError('need at least five matched, nonempty rounds')
    if any(not math.isfinite(v) or v < 0 for blocks in series.values() for b in blocks for v in b):
        raise ValueError('invalid measurement')
    n = len(series[candidate])

    def estimate(label, indices):
        return percentile([v for i in indices for v in series[label][i]], q)

    stats = {k: estimate(k, range(n)) for k in labels}
    best = min((k for k in labels if k != candidate), key=stats.get)
    delta = stats[candidate] - stats[best]
    verdict = 'ok'
    if delta > 0:
        rng = random.Random(753)
        diffs = []
        for _ in range(BOOTSTRAPS):
            picks = rng.choices(range(n), k=n)
            diffs.append(estimate(candidate, picks) - estimate(best, picks))
        # Flag a consistent slowdown. A positive point estimate by itself
        # stays visible as "watch", even on highly variable Windows hosts.
        verdict = 'regression' if percentile(diffs, 2.5) > 0 else 'watch'
    return dict(values=stats, best=best, delta=delta, verdict=verdict)


def validate(rows, labels, runs, samples, *, desktop='isolated'):
    """Require the same cases, repeats, sample bytes and viewport in every build."""
    expected = {(k, str(i), case) for k in labels for i in range(1, runs+1) for case in samples}
    actual = [(r['label'], r['run'], r.get('sample', r.get('action', 'stress'))) for r in rows]
    if len(actual) != len(expected) or set(actual) != expected:
        raise ValueError('missing, duplicated or mismatched cases')
    if len({(r['width'], r['height']) for r in rows}) != 1:
        raise ValueError('viewport changed')
    for r in rows:
        if 'sample' in r and samples[r['sample']] != r['sha256']:
            raise ValueError('different sample bytes')
        # Older versions of the stress tool could only run offscreen and omitted
        # this column. Older data must never be treated as visible rendering.
        legacy = 'offscreen' if 'files' in r else 'isolated'
        if (desktop not in ('offscreen', 'isolated') or
                (desktop == 'offscreen' and 'files' not in r) or
                r.get('desktop', legacy) != desktop or r.get('gpu', '0') != '0'):
            raise ValueError('different desktop placement or renderer')
        if 'files' in r and (r['files'], r['steps']) != ('10000', '500'):
            raise ValueError('stress workload changed')


def check(folder):
    meta = json.loads((folder/'builds.json').read_text(encoding='utf8'))
    candidate = meta['candidate']
    labels = meta['baselines'] + [candidate]
    results = []
    dimensions = set()
    for name, samples in [('startup', meta['samples']), ('memory', meta['samples']),
                          ('motion', ACTIONS), ('stress', ['stress'])]:
        with (folder/(name+'.csv')).open(encoding='utf8', newline='') as f:
            rows = list(csv.DictReader(f))
        runs = meta['counts'][name]
        placement = meta.get('stress_desktop', 'offscreen') if name == 'stress' else 'isolated'
        validate(rows, labels, runs, samples, desktop=placement)
        dimensions.add((rows[0]['width'], rows[0]['height']))
        if len(dimensions) != 1:
            raise ValueError('different window sizes across passes')
        for r in rows:
            if name in ('startup', 'memory'):
                if int(r['settled']) != int(name == 'memory'):
                    raise ValueError('wrong memory sampling point')
                r['gap_ms'] = float(r['controls_ms']) - float(r['first_ms'])
                if float(r['full_ms']) < float(r['first_ms']):
                    raise ValueError('invalid startup timestamps')

        def record(metric, sample=None, q=50):
            series = {k: [[] for _ in range(runs)] for k in labels}
            for row in rows:
                if sample is None or row.get('sample', row.get('action')) == sample:
                    series[row['label']][int(row['run'])-1].append(float(row[metric]))
            result = measure(series, candidate, q)
            results.append(dict(group=name, sample=sample, metric=metric, q=q, **result))

        if name == 'startup':
            for metric in ('first_ms', 'controls_ms', 'full_ms', 'gap_ms'):
                record(metric)
                record(metric, q=95)
            for sample in samples:
                record('first_ms', sample)
            record('full_ms', 'lake-24MP.jpg')
            record('first_peak_mib', 'lake-24MP.jpg')
        elif name == 'memory':
            record('private_mib')
            record('working_mib')
            record('peak_mib', 'lake-24MP.jpg')
        elif name == 'motion':
            for action in ACTIONS:
                record('response_ms', action)
        else:
            for metric in ('scan_ms', 'flips_ms', 'cache_mib', 'idle_mib', 'trim_mib', 'peak_mib'):
                record(metric)
    (folder/'comparison.json').write_text(json.dumps(results, indent=2, allow_nan=False), encoding='utf8')
    for r in results:
        values = ' '.join(f'{k}={v:.3f}' for k, v in r['values'].items())
        print(r['verdict'], r['group'], r['sample'] or 'all', r['metric'], 'P'+str(r['q']), values)
    return int(any(r['verdict'] == 'regression' for r in results))


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('folder', type=Path)
    sys.exit(check(p.parse_args().folder))
