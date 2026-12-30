"""Paired new-process measurements. Input image bytes are warmed before each launch."""
import argparse
import csv
import hashlib
import math
from pathlib import Path
import random
from statistics import median

from surface import Surface
from window import Window, qpc, run_benchmark

MIB = 1 << 20


def trial(exe, path, renderer, surface, settle, trace_only=False, wait_controls=False):
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    with Window(exe, path, renderer=renderer) as v:
        first = v.wait('image', 'preview', 'error')
        shape = v.size
        if first.stage == 'error':
            raise ValueError(f'{path.name} failed to load')
        if (surface.width, surface.height) != shape:
            raise RuntimeError('Monitor settings changed during the run')
        start_print = qpc()
        raster = None if trace_only else surface.paint(v)
        last = first if first.stage == 'image' else v.wait('image')
        ready = next(e for e in v.events if e.stage.endswith('_ready'))
        end = v.wait('settled') if settle else last
        if wait_controls and not any(e.stage == 'controls' for e in v.events):
            end = v.wait('controls')
        controls = next((e.since(v.start) for e in v.events if e.stage == 'controls'), None)
        assert v.title.startswith(path.name)
        return dict(sample=path.name, sha256=digest, width=shape[0], height=shape[1],
                    renderer=renderer, gpu=first.gpu, first_stage=first.stage,
                    process_ms=first.since(v.start)-first.entry_us/1000,
                    window_ms=v.events[0].since(v.start), ready_ms=ready.since(v.start),
                    entry_ms=first.entry_us/1000, first_ms=first.since(v.start),
                    raster_ms=1000*(raster-v.start)/first.hz if raster else math.nan,
                    print_ms=1000*(raster-start_print)/first.hz if raster else math.nan,
                    full_ms=last.since(v.start), controls_ms=controls, first_peak_mib=first.peak_private/MIB, private_mib=end.private/MIB,
                    peak_mib=end.peak_private/MIB, working_mib=end.working/MIB,
                    peak_working_mib=end.peak_working/MIB, cache_mib=end.cache/MIB)


def summary(rows):
    groups = sorted(set((r['label'], r['sample'], r['renderer']) for r in rows))
    print('version sample renderer n | first-p50 p95 raster-p50 p95 full-p50 private peak working')
    for key in groups:
        subset = [r for r in rows if (r['label'], r['sample'], r['renderer']) == key]
        def stats(column):
            values = sorted(float(row[column]) for row in subset)
            return median(values), values[math.ceil(.95*len(values))-1]
        result = [*stats('first_ms'), *stats('raster_ms'), *(stats(col)[0] for col in (
            'full_ms', 'private_mib', 'peak_mib', 'working_mib'))]
        print(*key, len(subset), '|', *(f'{v:.2f}' for v in result))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--exe', action='append', required=True, help='label=path')
    parser.add_argument('--renderer', default='auto', help='auto,gdi,d2d')
    parser.add_argument('--runs', type=int, default=25)
    parser.add_argument('--settle', action='store_true', help='sample memory after 800 ms')
    parser.add_argument('--trace-only', action='store_true', help='avoid a synchronous print during progressive decoding')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('samples', nargs='+', type=Path)
    parser.add_argument('--controls', action='store_true',
                        help='wait for the first controls paint (requires v1.0.4 or later)')
    args = parser.parse_args()
    exes = dict(item.split('=', 1) for item in args.exe)
    renderers = args.renderer.split(',')
    args.out.parent.mkdir(exist_ok=True, parents=True)
    cases = [(v, p, r) for v in exes for p in args.samples for r in renderers]
    rows = []
    rng = random.Random(17)
    with Window(next(iter(exes.values())), args.samples[0]) as warm:
        warm.wait('image')
        size = warm.size
    with Surface(size) as surface, args.out.open('w', newline='', encoding='utf8') as fp:
        for run in range(args.runs+1):
            rng.shuffle(cases)
            for version, p, renderer in cases:
                row = trial(exes[version], p, renderer, surface, args.settle and run > 0,
                            args.trace_only, args.controls)
                if not run:
                    continue
                row.update(label=version, run=run, settled=int(args.settle),
                           desktop='isolated' if Window.desktop else 'offscreen')
                if not rows:
                    writer = csv.DictWriter(fp, fieldnames=list(row))
                    writer.writeheader()
                writer.writerow(row)
                rows.append(row)
                fp.flush()
            if run and run % 10 == 0:
                print(f'{run} rounds complete', flush=True)
        summary(rows)


if __name__ == '__main__':
    run_benchmark(main)
