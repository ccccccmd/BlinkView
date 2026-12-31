"""Check a single wheel step with and without external paints.

A viewer that already has the pixels may never publish a decoded tile.
Observe image stability independently from the viewer's detail events.
"""
import argparse
import ctypes
import csv
import hashlib
from pathlib import Path
import random
from statistics import median
import time

from motion import wheel_point
from surface import Surface
from window import Window, qpc, run_benchmark


def observation(view, image, point):
    with Surface(view.size) as dib:
        width, height = view.size

        def capture():
            tick = dib.paint(view)
            digest = hashlib.sha256()
            # Avoid buttons, caption and dock. Read nine scanlines, not a full copy.
            for i in range(9):
                y = (160 + 60 * i) * height // 795
                x = 64 * width // 1260
                address = dib.pixels.value + 4 * (width * y + x)
                digest.update(ctypes.string_at(address, 4 * (width - 2 * x)))
            return tick, digest.digest()

        original = capture()[1]
        start = qpc()
        view.sync(0x20a, 120 << 16, point)
        frames = [capture()]
        while qpc() - start < image.hz / 4:
            time.sleep(.006)
            frames.append(capture())
        view.wait('settled')
        frames.append(capture())
        final = frames[-1][1]
        if original in (frames[0][1], final):
            raise ValueError('No visible zoom. Choose a large, textured image.')
        changed = (i + 1 for i, frame in enumerate(frames) if frame[1] != final)
        stable = max(changed, default=0)
        return dict(first_ms=(frames[0][0] - start) * 1000 / image.hz,
                    stable_ms=(frames[stable][0] - start) * 1000 / image.hz,
                    stable_from_first=int(stable == 0))


def trial(exe, path, memory):
    with Window(exe, path) as v:
        image = v.wait('image')
        if not any(e.stage == 'directory' for e in v.events):
            v.wait('directory')
        point = wheel_point(v)
        time.sleep(.16)
        if memory:
            start = qpc()
            v.post(0x20a, 120 << 16, point)
            end = v.wait('settled')
            if end.since(start) < 300:
                raise RuntimeError('Missed the memory sampling interval')
            result = dict(private_mib=end.private / (1 << 20),
                          peak_mib=end.peak_private / (1 << 20))
        else:
            result = observation(v, image, point)
        return dict(width=v.size[0], height=v.size[1], gpu=image.gpu, **result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--exe', action='append', required=True, help='label=path')
    parser.add_argument('--runs', type=int, default=12)
    parser.add_argument('--memory', action='store_true', help='omit all print calls')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('image', type=Path)
    args = parser.parse_args()
    programs = dict(item.split('=', 1) for item in args.exe)
    if args.runs < 1:
        parser.error('Use at least one run.')
    order = list(programs)
    rng = random.Random(324)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    rows = []
    with args.out.open('x', encoding='utf8', newline='') as f:
        for i in range(args.runs + 1):
            if i <= 1 or (i - 1) % len(order) == 0:
                rng.shuffle(order)
            else:
                order.append(order.pop(0))
            for label in order:
                row = trial(programs[label], args.image, args.memory)
                if not i:
                    continue
                row.update(label=label, run=i, sample=args.image.name,
                           sha256=hashlib.sha256(args.image.read_bytes()).hexdigest(),
                           desktop='isolated' if Window.desktop else 'offscreen')
                if not rows:
                    writer = csv.DictWriter(f, fieldnames=list(row))
                    writer.writeheader()
                rows.append(row)
                writer.writerow(row)
                f.flush()
    sizes = {(row['width'], row['height']) for row in rows}
    if len(sizes) != 1:
        raise ValueError(f'Mismatched window sizes: {sizes}')
    print(args.image.name, 'client', *next(iter(sizes)), 'runs', args.runs)
    keys = ('private_mib', 'peak_mib') if args.memory else ('first_ms', 'stable_ms')
    for label in programs:
        values = [row for row in rows if row['label'] == label]
        print(label, *(f'{k}={median(row[k] for row in values):.2f}' for k in keys))
        if not args.memory:
            print(label, 'stable on first paint', sum(r['stable_from_first'] for r in values), '/', len(values))


if __name__ == '__main__':
    run_benchmark(main)
