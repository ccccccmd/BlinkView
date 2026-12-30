"""Measure repeated operations from posting an input to receiving the new paint timestamp."""
import argparse
import csv
from pathlib import Path
import random
from startup import MIB, summary
from surface import Surface
from window import Window, qpc, run_benchmark


def run(exe, label, samples, renderer, count, trace_only):
    def command(v, dib, name, key, event):
        start = qpc()
        v.key(key)
        result = v.wait(event)
        end = float('nan') if trace_only else dib.paint(v)
        return dict(label=label, sample=name, renderer=renderer, gpu=result.gpu,
                    first_ms=result.since(start), raster_ms=1000*(end-start)/result.hz,
                    full_ms=result.since(start), private_mib=result.private/MIB,
                    peak_mib=result.peak_private/MIB, working_mib=result.working/MIB,
                    cache_mib=result.cache/MIB)
    with Window(exe, samples/'scroll.png', renderer=renderer) as v:
        v.wait('image')
        v.wait('directory')
        with Surface(v.size) as dib:
            yield command(v, dib, 'reader', 'W', 'detail')
            for i in range(count):
                yield command(v, dib, 'bottom', 35, 'detail')
                yield command(v, dib, 'home', 36, 'detail')
    with Window(exe, samples/'lake-24MP.jpg', renderer=renderer) as v:
        v.wait('image')
        with Surface(v.size) as dib:
            for i in range(count):
                yield command(v, dib, 'rotate', 'R', 'image')
    with Window(exe, samples/'icon.png', samples/'lake-24MP-seq.jpg', renderer=renderer) as v:
        v.wait('image')
        with Surface(v.size) as dib:
            yield command(v, dib, 'next', 39, 'image')
            for i in range(count):
                yield command(v, dib, 'back', 37, 'image')
                yield command(v, dib, 'return', 39, 'image')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--exe', action='append', required=True, help='label=path')
    p.add_argument('--samples', type=Path, default=Path('tests/samples'))
    p.add_argument('--renderer', default='auto')
    p.add_argument('--trace-only', action='store_true')
    p.add_argument('--runs', default=3, type=int)
    p.add_argument('--repeat', default=8, type=int)
    p.add_argument('--out', type=Path, required=True)
    a = p.parse_args()
    cases = [(*entry.split('=', 1), mode) for entry in a.exe for mode in a.renderer.split(',')]
    rows = []
    a.out.parent.mkdir(exist_ok=True, parents=True)
    rng = random.Random(49)
    with a.out.open('w', newline='', encoding='utf-8') as fp:
        for n in range(a.runs):
            rng.shuffle(cases)
            for label, exe, mode in cases:
                for row in run(exe, label, a.samples, mode, a.repeat, a.trace_only):
                    row['round'] = n+1
                    row['desktop'] = 'isolated' if Window.desktop else 'offscreen'
                    if not rows:
                        writer = csv.DictWriter(fp, fieldnames=list(row))
                        writer.writeheader()
                    writer.writerow(row)
                    fp.flush()
                    rows.append(row)
        summary(rows)


if __name__ == '__main__':
    run_benchmark(main)
