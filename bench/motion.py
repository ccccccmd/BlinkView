"""Time input to the requested photo or sharp detail in the native viewer."""
import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import random
from statistics import median
import time

from window import Window, qpc, run_benchmark, u


def wheel_point(v):
    width, height = v.size
    point = w.POINT(width // 2, height // 2)
    if not u.ClientToScreen(w.HWND(v.hwnd), c.byref(point)):
        raise c.WinError()
    return (point.x & 65535) | ((point.y & 65535) << 16)


def trial(exe, samples, action):
    photo = samples/'lake-24MP-seq.jpg'
    paths = {
        'first-next': (samples/'icon.png', photo),
        'first-width': (samples/'scroll.png',),
        'zoom-jpeg': (photo,),
        'zoom-png': (samples/'screen-4k.png',),
        'zoom-burst': (photo,),
        'scroll': (samples/'scroll.png',),
    }
    with Window(exe, *paths[action]) as v:
        image = v.wait('image')
        if action == 'first-next':
            start = qpc()
            v.key(39)
            end = v.wait('image', index=2)
            assert v.title.startswith(photo.name)
        elif action == 'first-width':
            v.wait('directory')
            start = qpc()
            v.key('W')
            end = v.wait('detail')
        else:
            if not any(t.stage == 'controls' for t in v.events):
                v.wait('controls')
            if not any(t.stage == 'directory' for t in v.events):
                v.wait('directory')
            if action == 'scroll':
                v.key('W')
                v.wait('detail')
            point = wheel_point(v)
            # Start from a stationary picture after the initial resize timer.
            time.sleep(.16)
            delta = -720 if action == 'scroll' else 120
            start = qpc()
            for _ in range(4 if action == 'zoom-burst' else 1):
                v.post(0x20a, (delta & 65535) << 16, point)
            end = v.wait('detail')
        control = next((e for e in v.events if e.stage == 'controls'), None)
        return dict(action=action, width=v.size[0], height=v.size[1],
                    first_ms=image.since(v.start), input_ms=(start-v.start)*1000/image.hz,
                    controls_ms=control.since(v.start) if control else None,
                    response_ms=end.since(start), total_ms=end.since(v.start),
                    peak_mib=end.peak_private/(1 << 20))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--exe', action='append', required=True, help='label=path')
    p.add_argument('--samples', type=Path, default=Path('tests/samples'))
    p.add_argument('--runs', type=int, default=10)
    p.add_argument('--out', type=Path, required=True)
    args = p.parse_args()
    cases = dict(item.split('=', 1) for item in args.exe)
    tests = [(k, a) for k in cases for a in (
        'first-next', 'first-width', 'zoom-jpeg', 'zoom-png', 'zoom-burst', 'scroll')]
    rng = random.Random(73)
    rows = []
    args.out.parent.mkdir(exist_ok=True, parents=True)
    with args.out.open('w', encoding='utf8', newline='') as f:
        for n in range(args.runs+1):
            rng.shuffle(tests)
            for label, action in tests:
                row = trial(cases[label], args.samples, action)
                if not n:
                    continue
                row.update(label=label, run=n, desktop='isolated' if Window.desktop else 'offscreen')
                if not rows:
                    writer = csv.DictWriter(f, fieldnames=list(row))
                    writer.writeheader()
                writer.writerow(row)
                rows.append(row)
                f.flush()
    for label, action in sorted(tests):
        results = [r for r in rows if r['label'] == label and r['action'] == action]
        print(label, action, len(results), 'response, total, peak',
              *(round(median(r[key] for r in results), 2)
                for key in ('response_ms', 'total_ms', 'peak_mib')))


if __name__ == '__main__':
    run_benchmark(main)
