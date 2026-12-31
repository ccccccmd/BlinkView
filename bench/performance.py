"""Measure multiple local builds on the same Windows desktop, then check for regressions."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

from regression import check

HERE = Path(__file__).resolve().parent
SAMPLES = ('icon.png', 'lake-24MP-seq.jpg', 'lake-24MP.jpg', 'scroll.png',
           'road.webp', 'screen-4k.png')


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--baseline', action='append', required=True, help='label=path')
    parser.add_argument('--candidate', required=True, help='label=path')
    parser.add_argument('--samples', type=Path, default=Path('tests/samples'))
    parser.add_argument('--extra', type=Path, action='append', default=[])
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--runs', type=int, default=25)
    parser.add_argument('--motion-runs', type=int, default=12)
    parser.add_argument('--memory-runs', type=int, default=5)
    parser.add_argument('--stress-runs', type=int, default=5)
    parser.add_argument('--offscreen-stress', action='store_true',
                        help='reproduce the legacy offscreen directory benchmark')
    args = parser.parse_args(argv)
    if min(args.runs, args.motion_runs, args.memory_runs, args.stress_runs) < 5:
        parser.error('each measurement needs at least five rounds')
    builds = [*args.baseline, args.candidate]
    cases = [spec.split('=', 1) for spec in builds]
    labels = [label for label, _ in cases]
    samples = [args.samples / s for s in SAMPLES] + args.extra
    if len(set(labels)) != len(labels) or not all(labels):
        parser.error('use distinct build labels')
    if len(set(p.name for p in samples)) != len(samples):
        parser.error('use distinct file names')
    meta = dict(candidate=labels[-1], baselines=labels[:-1],
                stress_desktop='offscreen' if args.offscreen_stress else 'isolated',
                binaries={k: hashlib.sha256(Path(v).read_bytes()).hexdigest() for k, v in cases},
                samples={p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in samples},
                counts=dict(startup=args.runs, memory=args.memory_runs,
                            motion=args.motion_runs, stress=args.stress_runs))
    args.out.mkdir(exist_ok=False, parents=True)
    (args.out / 'builds.json').write_text(json.dumps(meta, indent=2), encoding='utf8')
    exes = [part for spec in builds for part in ('--exe', spec)]

    def run(tool, name, *options):
        subprocess.run([sys.executable, '-B', HERE / (tool + '.py'), '--desktop',
                        *exes, '--out', args.out / (name + '.csv'), *options], check=True)

    run('startup', 'startup', '--trace-only', '--controls', '--runs', str(args.runs), *samples)
    run('startup', 'memory', '--trace-only', '--controls', '--settle',
        '--runs', str(args.memory_runs), *samples)
    run('motion', 'motion', '--runs', str(args.motion_runs), '--samples', args.samples)
    run('interaction', 'keyboard', '--trace-only', '--runs', '4', '--repeat', '8',
        '--samples', args.samples)
    from stress import compare
    compare(cases, args.stress_runs, 10000, 500, args.out / 'stress.csv',
            desktop=not args.offscreen_stress)
    return check(args.out)


if __name__ == '__main__':
    sys.exit(main())
