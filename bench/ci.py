"""Run an interleaved pair of native builds and write the GitHub job summary."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

import performance
from regression import measure, validate

LABELS = ('base', 'candidate')
PHOTOS = ('lake-24MP-seq.jpg', 'coast-24MP.jpg', 'lake-24MP.jpg', 'coast-progressive.jpg')
KEYS = ('reader', 'bottom', 'home', 'rotate', 'next', 'back', 'return')


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path):
    with path.open(encoding='utf8', newline='') as f:
        return list(csv.DictReader(f))


def paired(rows, metric, rounds, q=50):
    series = {key: [[] for _ in range(rounds)] for key in LABELS}
    for row in rows:
        series[row['label']][int(row['run']) - 1].append(float(row[metric]))
    return measure(series, 'candidate', q)


def keyboard(rows):
    values = {key: {label: [] for label in LABELS} for key in KEYS}
    for row in rows:
        if row['desktop'] != 'isolated' or row['gpu'] != '0':
            raise ValueError('keyboard renderer changed')
        values[row['sample']][row['label']].append(row)
    for key, builds in values.items():
        for label, trials in builds.items():
            expected = 1 if key in ('reader', 'next') else 8
            if sorted(int(t['round']) for t in trials) != sorted([1, 2, 3, 4] * expected):
                raise ValueError('incomplete keyboard trials')
            builds[label] = median(float(t['first_ms']) for t in trials)
    return values


def benchmark(args, meta):
    out, samples = args.out, args.samples
    builds = [f'base={args.baseline}', f'candidate={args.candidate}']
    exes = [arg for spec in builds for arg in ('--exe', spec)]

    def run(tool, name, *options):
        subprocess.run([sys.executable, '-B', performance.HERE / (tool + '.py'),
                        '--desktop', *exes, '--out', out / (name + '.csv'), *options], check=True)

    if args.mode == 'full':
        # check() returns 1 only for a completed comparison with timing or memory
        # findings. Invalid data, child process failures and assertions still raise.
        extra = [arg for name in meta['samples'] if name not in performance.SAMPLES
                 for arg in ('--extra', str(samples / name))]
        findings = performance.main(['--baseline', builds[0], '--candidate', builds[1],
                                     '--samples', str(samples), *extra, '--out', str(out)])
        if findings and meta['binaries']['base'] == meta['binaries']['candidate']:
            print('::notice::Identical executables. Review the runner variation in the summary.')
    else:
        out.mkdir(exist_ok=False, parents=True)
        if args.mode == 'jpeg':
            run('startup', 'startup', '--trace-only', '--controls', '--runs', '25',
                *(samples / name for name in meta['samples']))
        run('startup', 'memory', '--trace-only', '--controls', '--settle', '--runs', '5',
            *(samples / name for name in meta['samples']))

    for photo in meta.get('photos', PHOTOS):
        run('zoom', photo + '-zoom', '--runs', str(meta['zoom_runs']), samples / photo)
        run('zoom', photo + '-memory', '--runs', '5', '--memory', samples / photo)


def report(out, meta):
    detailed = meta['mode'] != 'quick'
    full = meta['mode'] == 'full'
    same = meta['binaries']['base'] == meta['binaries']['candidate']
    samples = meta['samples']
    memory = read(out / 'memory.csv')
    validate(memory, LABELS, 5, samples)
    if any(r['settled'] != '1' or float(r['full_ms']) < float(r['first_ms']) for r in memory):
        raise ValueError('expected valid, settled memory samples')
    size = (memory[0]['width'], memory[0]['height'])
    lines = [f"## {meta['arch']} · {meta['mode']} · {size[0]} × {size[1]} · GDI",
             '', f"**{meta['reference']} → {meta['revision']}**",
             '', 'Paired on one runner · 同机交错测量。P50 unless marked · 默认中位数。']
    if same:
        lines += ['', '**Identical executables · 两份程序字节相同，差值反映测量波动。**']

    def section(title):
        lines.extend(['', '### ' + title, '', '| Case 场景 | Metric 指标 | Base 基准 | Candidate 候选 | Δ |',
                      '|---|---|---:|---:|---:|'])

    def show(case, metric, values):
        a, b = (values[k] for k in LABELS)
        change = f'{(b - a) * 100 / a:+.1f}%' if a else '—'
        lines.append(f'| {case} | {metric} | {a:.3f} | {b:.3f} | {change} |')

    def check_size(rows):
        if any((r['width'], r['height']) != size for r in rows):
            raise ValueError('viewport changed between measurements')

    results = []
    if full:
        results = json.loads((out / 'comparison.json').read_text(encoding='utf8'))
    if detailed:
        start = read(out / 'startup.csv')
        check_size(start)
        validate(start, LABELS, 25, samples)
        if any(r['settled'] != '0' or float(r['full_ms']) < float(r['first_ms']) for r in start):
            raise ValueError('invalid startup sampling point')
    else:
        start = memory

    def add(group, case, rows, metric, count, q=50):
        result = paired(rows, metric, count, q)
        results.append(dict(group=group, sample=case, metric=metric, q=q, **result))
        return result['values']

    section('Startup and memory · 启动与内存')
    for photo in samples:
        times = [r for r in start if r['sample'] == photo]
        settled = [r for r in memory if r['sample'] == photo]
        for metric in ('first_ms', 'full_ms'):
            show(photo, metric, add('open', photo, times, metric, 25 if detailed else 5))
            if detailed:
                show(photo, metric + ' P95', add('open', photo, times, metric, 25, 95))
        for metric in ('private_mib', 'peak_mib', 'working_mib'):
            show(photo, metric, add('settled', photo, settled, metric, 5))

    section('One wheel step · 单格放大')
    for photo in meta.get('photos', PHOTOS):
        for suffix, count, fields in [('zoom', meta['zoom_runs'], ('first_ms', 'stable_ms')),
                                      ('memory', 5, ('private_mib', 'peak_mib'))]:
            rows = read(out / f'{photo}-{suffix}.csv')
            check_size(rows)
            validate(rows, LABELS, count, {photo: samples[photo]})
            for metric in fields:
                show(photo, metric, add('zoom', photo, rows, metric, count))
            if suffix == 'zoom':
                if any(float(r['stable_ms']) < float(r['first_ms']) for r in rows):
                    raise ValueError('invalid zoom timestamps')
                hits = [sum(int(r['stable_from_first']) for r in rows if r['label'] == k) for k in LABELS]
                lines.append(f'| {photo} | stable on first · 一次到位 | {hits[0]}/{count} | {hits[1]}/{count} | — |')

    if 'detail_samples' in meta:
        section('Detail paint on complex JPEGs · 复杂 JPEG 细节绘制')
        rows = read(out / 'detail.csv')
        check_size(rows)
        runs = meta['detail_runs']
        validate(rows, LABELS, runs, meta['detail_samples'])
        if any(float(r['detail_ms']) <= 0 or float(r['openpeak_mib']) > float(r['peak_mib'])
               for r in rows):
            raise ValueError('invalid JPEG detail measurements')
        for name in meta['detail_samples']:
            trials = [r for r in rows if r['sample'] == name]
            for metric in ('full_ms', 'openpeak_mib', 'detail_ms', 'peak_mib',
                           'private_mib', 'working_mib'):
                show(name, metric, add('detail', name, trials, metric, runs))

    if full:
        section('All images, motion and directory · 全样本、交互与目录')
        for r in results:
            if r['group'] in ('motion', 'stress') or r['sample'] is None:
                show(r['sample'] or r['group'], f"{r['metric']} P{r['q']}", r['values'])
        stress = read(out / 'stress.csv')
        for key in ('gdi_delta', 'user_delta'):
            show('stress', key + ' max', {k: max(int(r[key]) for r in stress if r['label'] == k)
                                         for k in LABELS})
        section('Keyboard · 键盘操作')
        for key, values in keyboard(read(out / 'keyboard.csv')).items():
            show(key, 'response_ms', values)

    flags = sorted({(f"zoom / {r['sample']}" if r['group'] == 'zoom' else r['sample'] or r['group'],
                     r['metric'], r['q'])
                    for r in results if r['verdict'] == 'regression'})
    lines.extend(['', '### Review · 需复核', '',
                  'Positive lower bound in paired resampling · 成对重采样中差值下界仍为正。'])
    lines.extend(f'- {case} · {metric} P{q}' for case, metric, q in flags)
    if not flags:
        lines.append('- None · 无')
    else:
        level = 'notice' if same else 'warning'
        print(f'::{level}::{len(flags)} differences to review on {meta["arch"]}.')
    lines += ['', 'Peak = median of process peaks · 峰值取各次进程峰值的中位数。',
              'New processes, warm file cache · 新进程，样图已有文件缓存。']
    (out / 'metrics.json').write_text(json.dumps(results, allow_nan=False, indent=2), encoding='utf8')
    return '\n'.join(lines) + '\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mode', choices=['quick', 'jpeg', 'full'], required=True)
    parser.add_argument('--arch', choices=['x64', 'ARM64'], required=True)
    parser.add_argument('--reference', default='base', help='version label for the supplied baseline')
    parser.add_argument('--baseline', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--samples', type=Path, default=Path('tests/samples'))
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    full = args.mode == 'full'
    names = dict.fromkeys([*performance.SAMPLES, *PHOTOS] if full else PHOTOS)
    meta = dict(mode=args.mode, arch=args.arch, photos=PHOTOS,
                zoom_runs=5 if args.mode == 'quick' else 12,
                revision=os.environ.get('GITHUB_SHA', 'local')[:12],
                reference=args.reference,
                samples={p: sha(args.samples / p) for p in names},
                binaries=dict(base=sha(args.baseline), candidate=sha(args.candidate)))
    print(json.dumps(meta))
    benchmark(args, meta)
    if full and args.arch == 'x64':
        from detail import measure_details
        builds = list(zip(LABELS, (args.baseline, args.candidate)))
        meta['detail_runs'] = 10
        meta['detail_samples'] = measure_details(
            builds, args.samples, args.out / 'detail.csv', meta['detail_runs'])
    (args.out / 'pair.json').write_text(json.dumps(meta, indent=2), encoding='utf8')
    summary = report(args.out, meta)
    print(summary)
    if path := os.environ.get('GITHUB_STEP_SUMMARY'):
        with open(path, 'a', encoding='utf8') as f:
            f.write(summary)


if __name__ == '__main__':
    main()
